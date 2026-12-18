//! Bulk study-document intake.
//!
//! A budget-conscious student dumps a stack of PDFs/notes before a test and we
//! ingest all of it on a local model — even a small one on a laptop — without
//! blowing the context window. The strategy borrows from a few fields:
//!   * MapReduce (distributed systems): split every document into context-sized
//!     chunks, distil each chunk into notes (map), fold the notes into one guide
//!     (reduce), recursing when the notes themselves overflow the window.
//!   * Hierarchical/recursive summarization (NLP): the reduce step compresses
//!     in passes so arbitrarily large inputs still land in a small context.
//!   * Active-recall pedagogy (learning science): the output is a study guide
//!     with practice questions, not a flat summary.
//!
//! This is the laptop-first tier: NO embeddings, NO vector store. The
//! powerful-PC tier (retrieval Q&A across all docs) layers on top later.
//! v1 favours "works, even if slow" over speed — optimizations come after.

use crate::llm_text::ModelText;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// One uploaded source document with its already-extracted plain text.
#[derive(Debug, Clone, Deserialize)]
pub struct StudySource {
    pub name: String,
    pub text: String,
}

/// Progress tick emitted as the pipeline works, so the UI never looks frozen.
#[derive(Debug, Clone, Serialize)]
pub struct IngestProgress {
    /// "mapping" | "reducing" | "done"
    pub stage: String,
    pub current: u32,
    pub total: u32,
    pub detail: String,
}

/// The finished study aid.
#[derive(Debug, Clone, Serialize)]
pub struct StudyDigest {
    pub guide_markdown: String,
    pub source_names: Vec<String>,
    pub chunk_count: u32,
}

/// What the person actually wants out of a long document.
///
/// This pipeline exists because a long document does not fit one context
/// window, so it has to be read in pieces. That is a question of SIZE. What
/// comes out at the end is a question of what was ASKED — and the two used to
/// be tied together: anything over the size limit was forced onto this route,
/// and this route only ever wrote study guides. "Summarise this in 5 bullets"
/// on a long paste (2026-09-16) ran 20 model passes over 63 minutes and handed
/// back a four-section study guide with practice questions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestGoal {
    /// They asked for study material: the guide, and any extras they named.
    StudyGuide,
    /// They asked something else of the document. Read it the same way, then
    /// do what they said — once — instead of building a guide.
    AnswerTask,
}

/// Tokens we reserve for the model's own output on each pass.
const MAP_OUTPUT_TOKENS: u32 = 420;
const REDUCE_OUTPUT_TOKENS: u32 = 1_200;
/// Hard ceiling on chunks so 30 huge PDFs can't pin the model for hours. Beyond
/// this we truncate (v1 is slow-but-bounded; smarter selection comes later).
const MAX_CHUNKS: usize = 240;

/// How many sections a question about a long document reads, unless it asks
/// for all of it. "what is this" about a 53 KB log (2026-09-26) read all seven
/// sections at ~1.5 minutes each — 11 minutes for "it's a GreenCube log".
const ANSWER_TASK_MAX_CHUNKS: usize = 2;

/// Words that say nothing about WHERE in a document the answer is.
const GENERIC_TASK_WORDS: &[&str] = &[
    "what", "whats", "is", "this", "that", "the", "a", "an", "it", "of", "in", "on", "to",
    "and", "or", "me", "my", "for", "about", "file", "document", "doc", "pdf", "text", "log",
    "explain", "summarise", "summarize", "summary", "tell", "describe", "please", "can", "you",
    "u", "could", "would", "does", "do", "say", "says", "mean", "means", "que", "es", "esto",
    "eso", "el", "la", "de", "del", "un", "una", "explica", "resume", "resumen", "dime", "sobre",
    "archivo", "documento", "este", "esta",
];

/// How long an answer about a document may run. A count asked for ("20
/// preguntas tipo test") needs room for every item: at the fixed 1,200 tokens,
/// twenty four-option questions came back as 12 and 15 (E2B, E4B, 2026-10-23).
/// At 90 per item E2B, which writes the right answer out in full, was cut in
/// question 20 (about 100 tokens each, 2026-10-24). Never more than half the
/// window, which also holds the material.
fn answer_output_tokens(task: &str, context_size: u32) -> u32 {
    let wanted = crate::commands::asked_item_count(task).map_or(0, |items| 120 + 120 * items);
    wanted.max(REDUCE_OUTPUT_TOKENS).min((context_size / 2).max(REDUCE_OUTPUT_TOKENS))
}

/// "Summarise it", "the main points": the question is about the whole
/// document, so no one passage holds the answer.
pub(crate) fn asks_for_an_overview(task: &str) -> bool {
    let padded = format!(" {} ", crate::routing::normalize(task));
    [
        " summar", " overview", " main point", " key point", " tldr", " tl dr", " resum", " puntos clave",
        " ideas principales", " what is this", " que es esto", " de que trata", " what is it about",
    ]
    .iter()
    .any(|phrase| padded.contains(phrase))
}

/// The paragraphs that answer a specific question about a long document, in
/// document order, within `budget` characters — or None when the question's
/// words point nowhere in particular. Rare words count most: in a history of
/// the Spanish Republic "república" is on every page and "Macià" on one.
/// Asked "who proclaimed the Catalan Republic?", picking whole sections by
/// word counts read the wrong two; and the sections were turned into general
/// study notes before answering, which dropped "cristae" from a biology
/// text that defines them (E2B, 2026-10-07).
/// The titles of a document's sections and clauses, in order, within `room` characters:
/// "1. OBJETO · 2. DURACIÓN · … · 6. ANIMALES DE COMPAÑÍA · … · ANEXO I". Sent beside the
/// passages picked for a question, so the engine knows what the document covers even where the
/// passages missed it: asked about "pet rules" in English, a Spanish lease got its other clauses
/// and the engine said it had no pet rules (set g, m43-m44, 26 Nov). None under three titles.
pub fn section_titles(chunks: &[(String, u32, String)], room: usize) -> Option<String> {
    let mut titles: Vec<String> = Vec::new();
    for (_, _, text) in chunks {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let first = words.first().copied().unwrap_or("");
            let numbered = first.len() <= 4
                && first.trim_end_matches(['.', ')']).chars().all(|c| c.is_ascii_digit())
                && first.ends_with(['.', ')'])
                && first.chars().any(|c| c.is_ascii_digit());
            let named = ["artículo", "articulo", "article", "clause", "cláusula", "clausula", "anexo", "annex", "apartado", "section", "sección", "capítulo", "chapter", "#"]
                .iter()
                .any(|w| first.to_lowercase().starts_with(w));
            let short_caps = line.chars().count() <= 60
                && line.chars().filter(|c| c.is_alphabetic()).count() >= 4
                && !line.chars().any(|c| c.is_lowercase());
            if !(numbered || named || short_caps) {
                continue;
            }
            // The title only: up to the first full stop after its first two words, at most 60 characters.
            let mut title = String::new();
            for (i, word) in words.iter().enumerate() {
                if title.chars().count() + word.chars().count() > 60 {
                    break;
                }
                if !title.is_empty() {
                    title.push(' ');
                }
                title.push_str(word);
                if i >= 1 && word.ends_with('.') && !(i == 0 && numbered) {
                    break;
                }
            }
            let title = title.trim_end_matches(['.', ':']).trim_start_matches('#').trim().to_string();
            if title.chars().count() >= 3 && !titles.contains(&title) {
                titles.push(title);
            }
        }
    }
    if titles.len() < 3 {
        return None;
    }
    let mut out = String::new();
    for title in &titles {
        if out.chars().count() + title.chars().count() + 3 > room {
            out.push_str(" · …");
            break;
        }
        if !out.is_empty() {
            out.push_str(" · ");
        }
        out.push_str(title);
    }
    Some(out)
}

pub fn select_passages(chunks: &[(String, u32, String)], task: &str, budget: usize) -> Option<String> {
    passages_for(chunks, task, budget, false)
}

/// `select_passages` for a document kept from an earlier turn: its newest part alone, with nothing in the question
/// pointing into it, does not come back. A rental contract read at the start of a party chat came back on every turn
/// and the invitation was written in Spanish (long-chat set L06, m77 Qwen, 7 Dec).
pub fn kept_passages(chunks: &[(String, u32, String)], task: &str, budget: usize) -> Option<String> {
    passages_for(chunks, task, budget, true)
}

fn passages_for(chunks: &[(String, u32, String)], task: &str, budget: usize, kept: bool) -> Option<String> {
    // "q deberes hay pa mañana" over a class group's exported chat: what is due is in the newest
    // messages, whatever words they use ("para el lunes", "lo del libro"), and the word matches
    // alone pointed at old ones (Hector, 21 Nov). A chronological file (a chat export, a log, a
    // mail dump) asked about now, tomorrow or the latest: its newest part, plus the matches.
    // Any question about a dated file reads a slice of its newest part too: what changed over
    // time (a meeting moved, a decision revised) is true in its newest mention, and the word
    // matches alone found the old one ("la reunión ha sido anulada", when a later email moved it).
    let share = if asks_about_lately(task) { budget / 2 } else { budget / 4 };
    if let Some(tail) = newest_part(chunks, share) {
        let room = budget.saturating_sub(tail.chars().count());
        let matches = select_matches(chunks, task, room).unwrap_or_default();
        if kept && matches.trim().is_empty() && !asks_about_lately(task) {
            return None;
        }
        return Some(if matches.trim().is_empty() { tail } else { format!("{matches}\n[…]\n{tail}") });
    }
    select_matches(chunks, task, budget)
}

/// Asks about now, tomorrow, the latest: words that point at the end of a chronological file.
#[cfg(test)]
mod p_m100_tests {
    #[test]
    fn a_kept_dated_file_comes_back_only_when_asked_about() {
        let mut text = String::from("CONTRATO DE ARRENDAMIENTO\n");
        for day in 1..=9 {
            text.push_str(&format!("{day:02}/03/2026 - Pago recibido del arrendatario por la vivienda de San Fernando, mensualidad\n"));
        }
        text.push_str("10/03/2026 - La fianza queda depositada en el organismo autonomico correspondiente\n");
        let chunks = vec![("contrato.txt".to_string(), 0, text)];
        assert!(super::kept_passages(&chunks, "write the invitation text for the parents, include an RSVP by 7 march", 1500).is_none());
        assert!(super::kept_passages(&chunks, "what was the latest payment", 1500).is_some(), "the latest: its newest part");
        assert!(super::kept_passages(&chunks, "donde esta la fianza", 1500).is_some(), "its words");
        assert!(super::select_passages(&chunks, "write the invitation text for the parents", 1500).is_some(), "a fresh file is unchanged");
    }
}

pub(crate) fn asks_about_lately(task: &str) -> bool {
    let padded = format!(" {} ", crate::routing::normalize(task));
    [
        " manana ", " tomorrow ", " hoy ", " today ", " tonight ", " esta semana ", " this week ", " next week ", " semana que viene ", " latest ", " last ", " recent",
        " ultimo ", " ultima ", " ultimos ", " ultimas ", " reciente", " dema ", " avui ", " aquesta setmana ", " pal lunes ", " para el lunes ", " for monday ",
        " what s new ", " whats new ", " que hay de nuevo ", " novedades ", " pendiente", " due ", " deberes ", " homework ", " tasques ", " deures ", " al final ", " finalmente ", " in the end ", " finally ", " al final", " ara ", " now ", " ahora ",
    ]
    .iter()
    .any(|w| padded.contains(w))
}

/// A line that dates what follows: a chat line ("21/11/26, 18:00 - Ana: ..."), a mail header
/// ("Fecha: vie, 9 oct 2026 08:30", "Date: ..."), or a short heading holding a full date ("Acta
/// de la reunión del 12 de octubre de 2026").
fn dated_line(line: &str) -> bool {
    let t = line.trim_start().trim_start_matches(['[', '(']);
    let digits: String = t.chars().take(10).collect();
    let parts: Vec<&str> = digits.split(|c: char| matches!(c, '/' | '-' | '.')).collect();
    let starts_dated = parts.len() >= 3 && parts[0].chars().all(|c| c.is_ascii_digit()) && !parts[0].is_empty() && parts[1].chars().all(|c| c.is_ascii_digit()) && !parts[1].is_empty();
    let lower = t.to_lowercase();
    let header = ["fecha:", "date:", "sent:", "enviado:", "enviat:", "data:", "datum:"].iter().any(|h| lower.starts_with(h));
    starts_dated || header || (t.chars().count() <= 100 && date_of(t).is_some_and(|(year, _, _)| year > 0))
}

/// (year, month, day) of the first date in a line: "21/11/26", "2026-11-21", "9 oct 2026",
/// "12 de octubre de 2026", "October 12, 2026"; year 0 when it has none.
pub(crate) fn date_of(line: &str) -> Option<(i32, u32, u32)> {
    const MONTHS: [&[&str]; 12] = [
        &["jan", "ene", "gen", "janv"], &["feb", "fev", "febr"], &["mar"], &["apr", "abr", "avr"], &["may", "mai", "maig", "mag"], &["jun", "juin", "juny", "giu"],
        &["jul", "juil", "lug"], &["aug", "ago", "ag", "aout", "agost"], &["sep", "set"], &["oct", "out", "ott"], &["nov"], &["dec", "dic", "des", "dez"],
    ];
    let words: Vec<String> = crate::routing::normalize(line).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    let number = |w: &str| w.parse::<u32>().ok();
    let year_of = |w: &str| number(w).filter(|y| (1900..=2100).contains(y)).map(|y| y as i32);
    let month_of = |w: &str| {
        (w.len() >= 3 && w.chars().all(|c| c.is_alphabetic()))
            .then(|| MONTHS.iter().position(|names| names.iter().any(|m| w.starts_with(m) && (w.len() == m.len() || m.len() >= 3))))
            .flatten()
            .map(|at| at as u32 + 1)
    };
    // Numbers joined by / - . in the raw line: 21/11/26, 2026-11-21.
    for token in line.split(|c: char| c.is_whitespace() || matches!(c, ',' | '[' | ']' | '(' | ')')) {
        let parts: Vec<&str> = token.split(['/', '-', '.']).collect();
        if parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 4 && p.chars().all(|c| c.is_ascii_digit())) {
            let n: Vec<u32> = parts.iter().filter_map(|p| p.parse().ok()).collect();
            if parts[0].len() == 4 && (1..=12).contains(&n[1]) && (1..=31).contains(&n[2]) {
                return Some((n[0] as i32, n[1], n[2]));
            }
            if (1..=31).contains(&n[0]) && (1..=12).contains(&n[1]) {
                let year = if parts[2].len() == 2 { 2000 + n[2] as i32 } else { n[2] as i32 };
                return Some((year, n[1], n[0]));
            }
        }
    }
    // Day, month name, year: "9 oct 2026", "12 de octubre de 2026"; or "October 12, 2026".
    for at in 0..words.len() {
        let skip = |i: usize| if words.get(i).is_some_and(|w| ["de", "del", "d", "of", "the"].contains(&w.as_str())) { i + 1 } else { i };
        if let Some(day) = number(&words[at]).filter(|d| (1..=31).contains(d)) {
            let m = skip(at + 1);
            if let Some(month) = words.get(m).and_then(|w| month_of(w)) {
                let y = skip(m + 1);
                return Some((words.get(y).and_then(|w| year_of(w)).unwrap_or(0), month, day));
            }
        }
        if let Some(month) = month_of(&words[at]) {
            if let Some(day) = words.get(at + 1).and_then(|w| number(w)).filter(|d| (1..=31).contains(d)) {
                if let Some(year) = words.get(at + 2).and_then(|w| year_of(w)) {
                    return Some((year, month, day));
                }
            }
        }
    }
    None
}

/// The newest part of a file that runs in date order (a chat export, a mail dump, minutes),
/// within `budget` characters, or None when no file reads as dated. Its pieces are joined in
/// order first, and the newest end is found by its dates: some exports put the newest first.
pub(crate) fn newest_part(chunks: &[(String, u32, String)], budget: usize) -> Option<String> {
    let mut files: Vec<(&str, String)> = Vec::new();
    for (name, _, text) in chunks {
        match files.iter_mut().find(|(n, _)| *n == name.as_str()) {
            Some((_, joined)) => {
                joined.push('\n');
                joined.push_str(text);
            }
            None => files.push((name.as_str(), text.clone())),
        }
    }
    let (_, text) = files.into_iter().filter(|(_, text)| text.lines().filter(|l| dated_line(l)).count() >= 6).max_by_key(|(_, text)| text.len())?;
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let dates: Vec<(i32, u32, u32)> = lines.iter().filter(|l| dated_line(l)).filter_map(|l| date_of(l)).filter(|(year, _, _)| *year > 0).collect();
    let newest_first = dates.len() >= 2 && dates.first() > dates.last();
    let mut kept: Vec<&str> = Vec::new();
    let mut used = 0;
    let order: Box<dyn Iterator<Item = &&str>> = if newest_first { Box::new(lines.iter()) } else { Box::new(lines.iter().rev()) };
    for line in order {
        let length = line.chars().count() + 1;
        if used + length > budget {
            break;
        }
        used += length;
        kept.push(line);
    }
    if !newest_first {
        kept.reverse();
    }
    (!kept.is_empty()).then(|| kept.join("\n"))
}

/// A whole-document ask (a summary, a quiz, "read all of it") about a document longer than the
/// message can carry: its headings and passages spread evenly over all of it, in order, gaps
/// marked, instead of its start and end alone (Hector, 21 Nov: "it doesn't read the full file").
pub fn spread_passages(chunks: &[(String, u32, String)], budget: usize) -> Option<String> {
    let several = chunks.len() > 1;
    let mut lines: Vec<String> = Vec::new();
    for (name, _, text) in chunks {
        if several {
            lines.push(format!("## {name}"));
        }
        lines.extend(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string));
    }
    let total: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
    if total <= budget || lines.is_empty() {
        return None;
    }
    let alnum = |line: &str| line.chars().filter(|c| c.is_alphanumeric()).count();
    let heading = |line: &str| {
        let n = line.chars().count();
        line.starts_with("## ")
            || (n <= 70 && alnum(line) >= 3 && !line.ends_with(['.', ',', ';']) && (line.starts_with('#') || line.chars().next().is_some_and(|c| c.is_ascii_digit() || c.is_uppercase())) && alnum(line) < 60)
    };
    let mut picked: Vec<usize> = Vec::new();
    let mut used = 0;
    // The headings first, up to a third of the room: the document's shape.
    for (at, line) in lines.iter().enumerate() {
        if heading(line) && used + line.chars().count() + 1 <= budget / 3 {
            used += line.chars().count() + 1;
            picked.push(at);
        }
    }
    // Then passages spread evenly over the whole text, each at most 300 characters.
    let paragraphs: Vec<usize> = (0..lines.len()).filter(|&at| !picked.contains(&at) && alnum(&lines[at]) >= 20).collect();
    if !paragraphs.is_empty() {
        let room = budget.saturating_sub(used);
        let each = paragraphs.iter().map(|&at| lines[at].chars().count().min(300) + 1).sum::<usize>() / paragraphs.len() + 6;
        let count = (room / each).clamp(1, paragraphs.len());
        for k in 0..count {
            let at = paragraphs[k * paragraphs.len() / count];
            picked.push(at);
        }
    }
    picked.sort_unstable();
    picked.dedup();
    let mut out = String::new();
    let mut last: Option<usize> = None;
    for at in picked {
        if last.is_some_and(|l| at > l + 1) {
            out.push_str("[…]\n");
        }
        let line: String = lines[at].chars().take(300).collect();
        out.push_str(&line);
        out.push('\n');
        last = Some(at);
    }
    Some(out.trim_end().to_string())
}

fn select_matches(chunks: &[(String, u32, String)], task: &str, budget: usize) -> Option<String> {
    // A person named who appears in one file only: that file is the one asked about.
    // One student's report was answered with another student's comment (11-11). A
    // short file has no rare words left to score once it is the only one: its text.
    // One record of several in one file ("Pupil: Daniel Mensah" on each of four report
    // pages): only that record. Daniel's comment was read from Sofia's page, which came
    // first and also had "teacher's comment" (robot files test, 14 Nov).
    let record = only_the_record_naming(chunks, task);
    let chunks: &[(String, u32, String)] = record.as_deref().unwrap_or(chunks);
    match only_the_file_naming(chunks, task) {
        Some(file) => passages_in(&file, task, budget).or_else(|| {
            let text = file.iter().map(|(_, _, t)| t.as_str()).collect::<Vec<_>>().join("

");
            (!text.trim().is_empty()).then(|| text.chars().take(budget).collect())
        }),
        None => passages_in(chunks, task, budget),
    }
}

fn passages_in(chunks: &[(String, u32, String)], task: &str, budget: usize) -> Option<String> {
    const LONGEST_PASSAGE: usize = 1_500;
    let plain = crate::routing::normalize(task);
    // The first six letters, so "proclamó" finds "proclamada" and
    // "mitochondrial" finds "mitochondria".
    let terms: Vec<String> = plain
        .split_whitespace()
        .filter(|word| word.chars().count() >= 3 && !GENERIC_TASK_WORDS.contains(word))
        .map(|word| word.chars().take(6).collect())
        .collect();
    if terms.is_empty() {
        return None;
    }
    // Every line, short ones included: a heading ("Artículo 47") is too short
    // to be a passage, but it is the answer to "which article…?". Only the
    // passages are scored; a picked passage brings the heading just above it
    // (Constitution, 2026-10-23: the housing text arrived without its number).
    // Each line with the file it came from: passages from two files arrived as
    // one text, and a question about one file was answered from the other.
    let (lines, from_file): (Vec<&str>, Vec<usize>) = chunks
        .iter()
        .enumerate()
        .flat_map(|(file, (_, _, text))| text.split('\n').map(move |line| (line.trim(), file)))
        .filter(|(line, _)| !line.is_empty())
        .unzip();
    let several_files = chunks.iter().map(|(name, _, _)| name).collect::<std::collections::HashSet<_>>().len() > 1;
    let alnum = |line: &str| line.chars().filter(|c| c.is_alphanumeric()).count();
    let paragraphs: Vec<usize> = (0..lines.len()).filter(|&at| alnum(lines[at]) >= 20).collect();
    let normalized: Vec<String> = paragraphs.iter().map(|&at| crate::routing::normalize(lines[at])).collect();
    let count = paragraphs.len() as f64;
    let weights: Vec<f64> = terms
        .iter()
        .map(|term| {
            let found_in = normalized.iter().filter(|paragraph| paragraph.contains(term.as_str())).count() as f64;
            if found_in == 0.0 { 0.0 } else { (count / found_in).ln() }
        })
        .collect();
    let mut scored: Vec<(f64, usize)> = normalized
        .iter()
        .enumerate()
        .map(|(at, paragraph)| {
            let score = terms
                .iter()
                .zip(&weights)
                .filter(|(term, _)| paragraph.contains(term.as_str()))
                .map(|(_, weight)| weight)
                .sum::<f64>();
            (score, paragraphs[at])
        })
        .filter(|(score, _)| *score > 0.5)
        .collect();
    // By meaning too, where the embedding router runs: a question in Spanish about an
    // English handbook ("cuántos días de vacaciones") or "can I keep a dog" about a
    // contract that says "mascotas" shares no word with its answer (robot files test,
    // 14 Nov: 9 of 15 long-PDF questions missed). Windows of a few lines, since a PDF
    // breaks each sentence over several.
    let by_meaning = closest_in_meaning(&lines, &from_file, task);
    if scored.is_empty() && by_meaning.is_empty() {
        return None;
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // The heading a passage belongs to: the nearest short line within the three
    // lines above it, skipping page furniture ("Subir", bracketed markers).
    let is_heading = |line: &str| alnum(line) < 20 && line.chars().count() <= 80 && alnum(line) >= 3 && !line.starts_with('[');
    // A numbered heading ("Artículo 28", "Chapter 3") up to twelve lines above:
    // a PDF's text breaks each paragraph into short lines, so the sentence about
    // strikes sat five lines under "Artículo 28" and came without it (2026-10-23).
    let heading_of = |at: usize| -> Option<usize> {
        (at.saturating_sub(12)..at)
            .rev()
            .find(|&before| is_heading(lines[before]) && lines[before].chars().any(|c| c.is_ascii_digit()))
            .or_else(|| (at.saturating_sub(3)..at).rev().find(|&before| is_heading(lines[before])))
    };
    let mut picked: Vec<usize> = Vec::new();
    let mut used = 0;
    for window in &by_meaning {
        let length: usize = window.clone().map(|at| lines[at].chars().count().min(LONGEST_PASSAGE) + 1).sum();
        if used + length > budget {
            continue;
        }
        used += length + 2;
        picked.extend(window.clone());
        if let Some(h) = heading_of(window.start).filter(|h| !picked.contains(h)) {
            used += lines[h].chars().count() + 2;
            picked.push(h);
        }
    }
    let by_meaning_used = used;
    // Once there is enough to answer from, the weak matches stay out: the window
    // filled to the top cost E4B 30 s of reading for a one-line fact, and the fact
    // sat among 2,700 tokens of near misses (robot, 2026-10-31).
    const ENOUGH: usize = 3_000;
    let best = scored.first().map_or(0.0, |(score, _)| *score);
    for (score, at) in scored {
        // Only the word matches count toward enough: windows by meaning came first and
        // crowded out "which region grew fastest" from a quarterly review (robot, 14 Nov).
        if used - by_meaning_used >= ENOUGH && score < best * 0.6 {
            break;
        }
        if picked.contains(&at) {
            continue;
        }
        let length = lines[at].chars().count().min(LONGEST_PASSAGE);
        let heading = heading_of(at).filter(|h| !picked.contains(h));
        let extra = heading.map_or(0, |h| lines[h].chars().count() + 2);
        if used + length + extra > budget {
            continue;
        }
        used += length + extra + 2;
        picked.push(at);
        if let Some(h) = heading {
            picked.push(h);
        }
    }
    if picked.is_empty() {
        return None;
    }
    picked.sort_unstable();
    picked.dedup();
    // Sections a later passage replaces ("From 1 March 2026, Section 7.2 is replaced as
    // follows"): both reached the engine and it answered from the old one (two remote days
    // instead of three, EUR 0.29 instead of 0.32, robot files test, 14 Nov). The old
    // section's heading is marked.
    // The update's own words go beside the old text: a mark alone was not enough, Cube 4B
    // still answered 0.29 (robot files test, 14 Nov).
    // The section a line sits in: the nearest line above (or itself) that starts with a
    // section number ("7.2 Number of remote days").
    let section_of = |at: usize| -> Option<String> {
        (at.saturating_sub(12)..=at)
            .rev()
            .map(|before| lines[before].split_whitespace().next().unwrap_or("").trim_end_matches('.'))
            .find(|first| (first.contains('.') && first.chars().all(|c| c.is_ascii_digit() || c == '.')) || (first.len() <= 3 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit())))
            .map(str::to_string)
    };
    // Read from the whole file, not only what was picked: "cuántos días de vacaciones"
    // picked the old section 4.2 and not the update near the end, so the old 23 days were
    // answered (robot files test, 14 Nov).
    let replaced: Vec<(String, String)> = (0..lines.len())
        .filter_map(|at| {
            let number = section_replaced_in(lines[at])?;
            // A line inside the section it names does not change it ("Where an update in
            // Section 19 changes an earlier section..." sits in section 19).
            if section_of(at).as_deref() == Some(number.as_str()) {
                return None;
            }
            let mut text = lines[at].trim().to_string();
            if let Some(next) = lines.get(at + 1).filter(|l| l.chars().filter(|c| c.is_alphanumeric()).count() >= 20) {
                text.push(' ');
                text.push_str(next.trim());
            }
            Some((number, text.chars().take(250).collect()))
        })
        .fold(Vec::new(), |mut kept: Vec<(String, String)>, (number, text)| {
            // One note a section: an update's second line often names it again.
            if !kept.iter().any(|(n, _)| *n == number) {
                kept.push((number, text));
            }
            kept
        });
    // Where each replaced section's note goes: after its line with a figure in it (the old
    // value), else after its first line.
    let mut note_after: Vec<(usize, String, String)> = Vec::new();
    for (number, text) in &replaced {
        let in_section: Vec<usize> = picked.iter().copied().filter(|&at| section_of(at).as_deref() == Some(number.as_str()) && section_replaced_in(lines[at]).is_none()).collect();
        // A figure in digits or in words ("up to two days per week").
        const NUMBER_WORDS: &[&str] = &["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "uno", "una", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez"];
        let with_figure = in_section.iter().copied().find(|&at| {
            lines[at].split_whitespace().skip(1).any(|w| w.chars().any(|c| c.is_ascii_digit()) || NUMBER_WORDS.contains(&crate::routing::normalize(w).as_str()))
        });
        if let Some(at) = with_figure.or_else(|| in_section.first().copied()) {
            note_after.push((at, number.clone(), text.clone()));
        }
    }
    let mut material = String::new();
    let mut previous: Option<usize> = None;
    for at in picked {
        let new_file = previous.map_or(true, |before| chunks[from_file[before]].0 != chunks[from_file[at]].0);
        if let Some(before) = previous {
            material.push_str(if new_file || at == before + 1 { "\n\n" } else { "\n\n[…]\n\n" });
        }
        if several_files && new_file {
            material.push_str(&format!("[from {}]\n", chunks[from_file[at]].0));
        }
        material.extend(lines[at].chars().take(LONGEST_PASSAGE));
        for (_, number, text) in note_after.iter().filter(|(after, _, _)| *after == at) {
            material.push_str(&format!(" [section {number} was changed later in this document: \"{text}\"]"));
        }
        previous = Some(at);
    }
    Some(material)
}

/// The section a passage says it replaces or changes: "Section 7.2 is replaced as
/// follows", "the mileage rate in Section 13.4 is increased to", "la cláusula 5 queda
/// modificada". None for any other passage.
fn section_replaced_in(line: &str) -> Option<String> {
    let lower = crate::text_safe::lower(line);
    const CHANGED: &[&str] = &[
        "is replaced", "are replaced", "replaces", "is amended", "amends", "is superseded", "supersedes", "is increased", "is reduced", "is raised", "is lowered", "is changed to", "now reads",
        "queda modificad", "queda sustituid", "se sustituye", "sustituye a", "se modifica", "se incrementa", "se reduce", "est remplac", "est modifi", "wird ersetzt", "viene sostituit",
    ];
    if !CHANGED.iter().any(|c| lower.contains(c)) {
        return None;
    }
    const NAMES: &[&str] = &["section ", "clause ", "article ", "sección ", "seccion ", "cláusula ", "clausula ", "artículo ", "articulo ", "apartado ", "article ", "abschnitt ", "articolo "];
    NAMES.iter().find_map(|name| {
        let at = lower.find(name)? + name.len();
        let number: String = lower[at..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let number = number.trim_end_matches('.').to_string();
        (!number.is_empty() && number.chars().next().is_some_and(|c| c.is_ascii_digit())).then_some(number)
    })
}

/// The windows of lines closest in meaning to the question (at most four, each a few
/// lines of one file, about 400 characters), best first. Empty without the embedding
/// router, for a file of a single window, or when nothing is close.
fn closest_in_meaning(lines: &[&str], from_file: &[usize], task: &str) -> Vec<std::ops::Range<usize>> {
    const WINDOW: usize = 400;
    const KEEP: usize = 4;
    const FLOOR: f32 = 0.30;
    if !crate::embed_router::ready() || lines.len() < 4 {
        return Vec::new();
    }
    let mut windows: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0;
    let mut size = 0;
    for at in 0..lines.len() {
        if at > start && from_file[at] != from_file[start] {
            windows.push(start..at);
            start = at;
            size = 0;
        }
        size += lines[at].chars().count() + 1;
        if size >= WINDOW {
            windows.push(start..at + 1);
            start = at + 1;
            size = 0;
        }
    }
    if start < lines.len() {
        windows.push(start..lines.len());
    }
    if windows.len() < 2 || windows.len() > 600 {
        return Vec::new();
    }
    let Some(question) = crate::embed_router::search_query(task) else { return Vec::new() };
    let texts: Vec<String> = windows.iter().map(|w| lines[w.clone()].join(" ")).collect();
    let vectors = crate::embed_router::passages(&texts);
    let mut scored: Vec<(f32, std::ops::Range<usize>)> = windows
        .into_iter()
        .zip(vectors)
        .filter_map(|(w, v)| Some((v?.iter().zip(&question).map(|(a, b)| a * b).sum::<f32>(), w)))
        .filter(|(sim, _)| *sim >= FLOOR)
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().take(KEEP).map(|(_, w)| w).collect()
}

/// The section of a file of repeated records that a name in the question points at: a
/// header label repeated on two or more lines ("Pupil:", "Employee:", "Invoice to:"), one
/// of them naming the person asked about, read up to the next one. None when no such
/// header names anyone asked about.
fn only_the_record_naming(chunks: &[(String, u32, String)], task: &str) -> Option<Vec<(String, u32, String)>> {
    let asked: std::collections::HashSet<String> = crate::routing::normalize(task).split_whitespace().filter(|w| w.chars().count() >= 3).map(str::to_string).collect();
    for (name, page, text) in chunks {
        let lines: Vec<&str> = text.lines().collect();
        let label_of = |line: &str| -> Option<String> {
            let (label, value) = line.trim().split_once(':')?;
            let label = label.trim();
            (label.chars().count() >= 3 && label.chars().count() <= 25 && label.chars().all(|c| c.is_alphabetic() || c == ' ') && !value.trim().is_empty()).then(|| label.to_lowercase())
        };
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut values: std::collections::HashMap<String, std::collections::HashSet<String>> = std::collections::HashMap::new();
        for line in &lines {
            if let Some(label) = label_of(line) {
                let value = line.split_once(':').map(|(_, v)| crate::routing::normalize(v.split("   ").next().unwrap_or(v))).unwrap_or_default();
                values.entry(label.clone()).or_default().insert(value);
                *counts.entry(label).or_default() += 1;
            }
        }
        // A record header names a different one each time: "Apologies: Ben Larsen" in
        // several meetings is no record, and "how many meetings did Ben miss" read one
        // meeting only (robot files test, 14 Nov).
        counts.retain(|label, n| values.get(label).is_some_and(|v| v.len() == *n));
        for (at, line) in lines.iter().enumerate() {
            let Some(label) = label_of(line).filter(|l| counts.get(l).is_some_and(|n| *n >= 2)) else { continue };
            // The value right after the label, up to a wide gap ("Pupil: Daniel Mensah     Class: 5B").
            let value = line.split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
            let value = value.split("   ").next().unwrap_or(value);
            // A record names one thing; "Present: Helen Okafor, Ben Larsen, ..." is a list
            // (meeting minutes, 14 Nov).
            if value.contains(',') || value.split_whitespace().count() > 5 {
                continue;
            }
            let names: Vec<String> = value
                .split_whitespace()
                .filter(|w| w.chars().next().is_some_and(char::is_uppercase) && w.chars().count() >= 3 && w.chars().all(char::is_alphabetic))
                .map(crate::routing::normalize)
                .collect();
            if !names.iter().any(|n| asked.contains(n)) {
                continue;
            }
            let end = (at + 1..lines.len()).find(|&next| label_of(lines[next]).as_deref() == Some(label.as_str())).unwrap_or(lines.len());
            return Some(vec![(name.clone(), *page, lines[at..end].join("\n"))]);
        }
    }
    None
}

/// The chunks of the one file a question's name points at: a capitalised word in
/// the question ("Lucía", "Pablo") found in exactly one of several files. None when
/// there is one file, no name, or the name is in several.
fn only_the_file_naming(chunks: &[(String, u32, String)], task: &str) -> Option<Vec<(String, u32, String)>> {
    let files: Vec<&str> = {
        let mut names: Vec<&str> = chunks.iter().map(|(name, _, _)| name.as_str()).collect();
        names.dedup();
        names
    };
    if files.len() < 2 {
        return None;
    }
    let names_in_task: Vec<String> = task
        .split(|c: char| !c.is_alphabetic())
        .enumerate()
        .filter(|(i, w)| *i > 0 && w.chars().count() >= 3 && w.chars().next().is_some_and(char::is_uppercase) && w.chars().skip(1).all(char::is_lowercase))
        .map(|(_, w)| crate::routing::normalize(w))
        .collect();
    for name in names_in_task {
        let holding: Vec<&str> = files
            .iter()
            .copied()
            .filter(|file| {
                chunks
                    .iter()
                    .filter(|(n, _, _)| n == file)
                    .any(|(_, _, text)| crate::routing::normalize(text).split_whitespace().any(|w| w == name))
            })
            .collect();
        if holding.len() == 1 {
            return Some(chunks.iter().filter(|(n, _, _)| n == holding[0]).cloned().collect());
        }
    }
    None
}

fn skimmed_note(task: &str) -> &'static str {
    use crate::app_lang::Lang;
    let lang = if crate::commands::reads_as_spanish(task) && !matches!(crate::app_lang::of(task), Lang::Ca) {
        Lang::Es
    } else {
        crate::app_lang::of(task)
    };
    match lang {
        Lang::Ca => "\n\n> És un fitxer llarg, així que n'he llegit les parts que més importen per a la teva \
                     pregunta. Demana'm que el llegeixi sencer si ho necessites.",
        Lang::Es => "\n\n> Es un archivo largo, así que he leído las partes que más importan para tu \
                     pregunta. Pide que lo lea entero si lo necesitas.",
        Lang::Fr => "\n\n> C'est un long fichier, j'ai donc lu les passages les plus utiles pour ta \
                     question. Demande-moi de tout lire si tu en as besoin.",
        Lang::Pt => "\n\n> É um ficheiro grande, por isso li as partes que mais importam para a tua \
                     pergunta. Pede-me para ler tudo se precisares.",
        Lang::It => "\n\n> È un file lungo, quindi ho letto le parti più utili per la tua \
                     domanda. Chiedimi di leggerlo tutto se ne hai bisogno.",
        Lang::De => "\n\n> Das ist eine lange Datei, deshalb habe ich die wichtigsten Stellen für deine \
                     Frage gelesen. Sag Bescheid, wenn ich alles lesen soll.",
        Lang::Nl => "\n\n> Dit is een lang bestand, dus ik heb de belangrijkste delen voor je \
                     vraag gelezen. Vraag me gerust om alles te lezen als je dat wilt.",
        Lang::En => "\n\n> This is a long file, so I read the parts that matter most for your \
                     question. Ask me to read all of it if you need that.",
    }
}

/// They asked for the whole thing: skimming would not be what they asked.
pub(crate) fn asks_to_read_everything(task: &str) -> bool {
    let plain = crate::routing::normalize(task);
    let padded = format!(" {plain} ");
    [" all of it ", " whole ", " entire ", " every ", " todo ", " entero ", " completo ", " sencer ", " sencera "]
        .iter()
        .any(|phrase| padded.contains(phrase))
}

/// Pick the sections worth reading for a question about a long document.
///
/// A general question ("what is this", "summarise it") reads the start and
/// the end: that is where a document says what it is and where it got to. A
/// specific one reads the sections that mention its words. Returned in
/// document order, with whether anything was left unread.
fn select_chunks_for_task(
    chunks: Vec<(String, u32, String)>,
    task: &str,
    keep: usize,
) -> (Vec<(String, u32, String)>, bool) {
    if chunks.len() <= keep || asks_to_read_everything(task) {
        return (chunks, false);
    }
    let plain = crate::routing::normalize(task);
    let terms: Vec<&str> = plain
        .split_whitespace()
        .filter(|w| w.chars().count() >= 3 && !GENERIC_TASK_WORDS.contains(w))
        .collect();
    let mut picked: Vec<usize> = Vec::new();
    if !terms.is_empty() {
        let mut scored: Vec<(usize, usize)> = chunks
            .iter()
            .enumerate()
            .map(|(i, (_, _, text))| {
                let lower = crate::routing::normalize(text);
                (terms.iter().map(|t| lower.matches(t).count()).sum(), i)
            })
            .filter(|(score, _)| *score > 0)
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        picked = scored.into_iter().take(keep).map(|(_, i)| i).collect();
    }
    if picked.is_empty() {
        picked = vec![0, chunks.len() - 1];
        picked.truncate(keep.max(1));
    }
    picked.sort_unstable();
    picked.dedup();
    let kept = chunks
        .into_iter()
        .enumerate()
        .filter(|(i, _)| picked.contains(i))
        .map(|(_, c)| c)
        .collect();
    (kept, true)
}
/// Max recursive reduce rounds before we force a final truncating pass.
const MAX_REDUCE_DEPTH: u32 = 3;

/// Character budget for the text we feed one pass, derived from the model's
/// context window. ~3 chars/token (conservative for English) and we leave room
/// for the instruction template plus the model's generated output.
pub fn chunk_char_budget(context_size: u32, reserved_output_tokens: u32) -> usize {
    chunk_char_budget_at(context_size, reserved_output_tokens, 2.0)
}

fn chunk_char_budget_at(context_size: u32, reserved_output_tokens: u32, chars_per_token: f64) -> usize {
    // Reserve the output AND the prompt template (system + instructions wrapped
    // around the chunk, plus BOS). Forgetting the template made map prompts
    // overflow a small RAM-clamped context (2048), so every chunk was rejected
    // and the guide came back empty. ~2 chars/token is conservative: dense
    // notes/formulas tokenize near 2, and generate_with's length guard skips any
    // straggler that still overflows rather than failing the whole batch.
    const TEMPLATE_TOKENS: u32 = 500;
    let budget_tokens = context_size
        .saturating_sub(reserved_output_tokens + TEMPLATE_TOKENS)
        .max(256);
    (budget_tokens as f64 * chars_per_token) as usize
}

/// How many characters of this material make one token for this engine,
/// measured with its own tokenizer, less a tenth for safety. The fixed guess
/// of 2 cut ordinary prose into twice the pieces it needed — each piece a
/// whole engine pass — when Gemma reads ~4 characters per token of English
/// or Spanish (2026-10-07). Dense notes still measure near 2.
pub fn chars_per_token<C: Fn(&str) -> usize>(sources: &[StudySource], count_tokens: C) -> f64 {
    let sample: String = sources.iter().flat_map(|source| source.text.chars()).take(24_000).collect();
    let tokens = count_tokens(&sample);
    if tokens == 0 {
        return 2.0;
    }
    (sample.chars().count() as f64 / tokens as f64 * 0.9).clamp(2.0, 5.0)
}

/// Split a document into chunks no larger than `max_chars`, preferring natural
/// paragraph boundaries and hard-splitting any paragraph that is itself too big.
pub fn chunk_document(text: &str, max_chars: usize) -> Vec<String> {
    // Minimal floor only to keep the hard-split loop well-defined; the real
    // budget comes from chunk_char_budget (always well above this).
    let max_chars = max_chars.max(16);

    // First break into units that each fit, preferring blank-line boundaries.
    let mut units: Vec<String> = Vec::new();
    for para in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        if para.chars().count() <= max_chars {
            units.push(para.to_string());
        } else {
            let chars: Vec<char> = para.chars().collect();
            let mut start = 0;
            while start < chars.len() {
                let end = (start + max_chars).min(chars.len());
                units.push(chars[start..end].iter().collect());
                start = end;
            }
        }
    }

    // Greedily pack units into chunks up to the budget.
    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    for unit in units {
        if !current.is_empty() && current.chars().count() + unit.chars().count() + 2 > max_chars {
            chunks.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push_str("\n\n");
        }
        current.push_str(&unit);
    }
    if !current.trim().is_empty() {
        chunks.push(current);
    }
    chunks
}

/// ChatML for most models, Gemma's turn format when the path says gemma. Mirrors
/// `commands::apply_chat_template` but with a study-tutor system message.
/// Wrap a system+user turn in the model's chat template.
///
/// `force_close_think`: when true, pre-seed an empty, already-closed `<think>`
/// block on the assistant turn for ChatML `<think>`-using models (Qwen3,
/// LFM2.5) so the model resumes AFTER `</think>` and writes the answer
/// immediately instead of burning the output budget reasoning. We use this on
/// the single-pass study path (small doc → reasoning is pure latency), NOT on
/// map-reduce (where some reasoning can aid quality and the per-pass token
/// budget already bounds it). Gemma uses a different turn format and no ChatML
/// think block, so the trick is a no-op there.
thread_local! {
    /// Language the person asked in, for every prompt of one digest
    /// (set by `build_digest`). Every instruction here is English, so without
    /// this a Spanish, Catalan, French, German, Italian, Portuguese or Dutch
    /// request about an attached document came back in English.
    static REPLY_LANG: std::cell::Cell<crate::app_lang::Lang> = const { std::cell::Cell::new(crate::app_lang::Lang::En) };
    /// Bench only: answer questions the older way, from section notes.
    static PASSAGES_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Bench only: `true` answers questions about long documents from section
/// notes, as before passages, to compare the two.
pub fn set_passages_off_for_bench(off: bool) {
    PASSAGES_OFF.with(|cell| cell.set(off));
}

fn reply_language_instruction(lang: crate::app_lang::Lang) -> Option<&'static str> {
    use crate::app_lang::Lang;
    match lang {
        Lang::En => None,
        Lang::Es => Some(" Write your whole reply in Spanish."),
        Lang::Ca => Some(" Write your whole reply in Catalan."),
        Lang::Fr => Some(" Write your whole reply in French."),
        Lang::Pt => Some(" Write your whole reply in Portuguese."),
        Lang::It => Some(" Write your whole reply in Italian."),
        Lang::De => Some(" Write your whole reply in German."),
        Lang::Nl => Some(" Write your whole reply in Dutch."),
    }
}

fn wrap_chat_prompt(model_path: &str, system: &str, user: &str, force_close_think: bool) -> String {
    let mut system = system.to_string();
    if let Some(instr) = reply_language_instruction(REPLY_LANG.with(std::cell::Cell::get)) {
        system.push_str(instr);
    }
    let mut prompt = crate::models::render_chat_prompt(None, model_path, &system, &[], user)
        .expect("fallback chat adapters are infallible");
    let lower = model_path.to_ascii_lowercase();
    if force_close_think && (lower.contains("qwen3") || lower.contains("lfm")) {
        prompt.push_str("<think>\n\n</think>\n\n");
    }
    prompt
}

/// MAP prompt: distil one excerpt into factual study notes.
pub fn build_map_prompt(
    model_path: &str,
    source_name: &str,
    chunk_index: u32,
    chunk: &str,
) -> String {
    let system = "You are an expert tutor preparing a student for an exam. You pull the \
        substance out of their material into clean study notes.";
    let user = format!(
        "/no_think\nFrom this excerpt of \"{source_name}\" (part {n}), capture what the student needs to study.\n\
         - If it has explanations or facts, write concise notes (key concepts, definitions, formulas, dates, cause/effect) as short bullets.\n\
         - If it is a list of topics or objectives (a \"learning list\"), list those topic names — they will be taught later.\n\
         - Only reply exactly (no notes) if the excerpt is truly empty or unreadable (page numbers, headers, blank).\n\n\
         EXCERPT:\n{chunk}",
        n = chunk_index + 1,
    );
    // No reasoning: a thinking engine spent the 420 tokens thinking, the cut-off thought
    // was dropped, every part came back with no notes, and the guide of a readable 30 KB
    // history text failed as "not enough readable detail" (Qwen3.5 4B, 297 s, 2026-11-04).
    wrap_chat_prompt(model_path, system, &user, true)
}

/// REDUCE prompt: fold a batch of notes into one organized study guide.
pub fn build_reduce_prompt(model_path: &str, source_names: &[String], notes: &str) -> String {
    let system = "You are an expert tutor. You turn a student's notes and topic lists into one \
        clean, accurate, exam-ready study guide.";
    let sources = source_names.join(", ");
    let user = format!(
        "/no_think\nThese notes and topics were pulled from: {sources}.\n\
         Combine them into ONE study guide in Markdown. Where the notes give detail, condense it; \
         where they only name a topic, TEACH that topic with the key facts a student needs. \
         Stay strictly on the topics present — do NOT add unrelated topics.\n\
         Sections:\n\
         1. ## Overview\n\
         2. ## Key Concepts — grouped by topic, deduplicated\n\
         3. ## Key Terms — `term` — definition\n\
         4. ## Practice Questions — 5-8 active-recall questions, each with a brief answer.\n\n\
         NOTES:\n{notes}"
    );
    // No reasoning either: thinking inside the guide's 1,200 tokens leaves less guide,
    // or none (see `build_map_prompt`).
    wrap_chat_prompt(model_path, system, &user, true)
}

/// How long the single-pass study guide should be, scaled to how much source
/// material there is — the SAME heuristic as `workspace_targets`, relabelled for
/// the guide's markdown sections. A 40-word doc shouldn't be padded into a full
/// Overview + every section + 5-8 questions (~512 generated tokens of pure
/// latency from almost no source); a textbook dump still earns the full guide.
/// Scales on alphanumeric SOURCE characters, with the same thin-doc floor and
/// the guide's own output ceiling (REDUCE_OUTPUT_TOKENS) for large material.
struct GuideTargets {
    concepts: usize,
    terms: usize,
    questions: usize,
    max_tokens: u32,
}

fn guide_targets(source_alnum: usize) -> GuideTargets {
    // Same divisors and clamps as workspace_targets (consistency between the two
    // passes), mapped onto the guide's sections: key concepts <- cards, practice
    // questions <- questions, key terms <- plan.
    let concepts = (3 + source_alnum / 900).clamp(3, 12);
    let questions = (2 + source_alnum / 1_200).clamp(2, 8);
    let terms = (2 + source_alnum / 1_500).clamp(2, 6);
    let items = (concepts + terms + questions) as u32;
    // Same shape as the workspace pass (base + per-item, clamped). Recalibrated
    // up from 120+80/item after a rich multi-topic doc (~2.2k chars, 9 items)
    // truncated verbose-but-good models mid-guide: a markdown section (a concept
    // with its explanation, a term + definition, a Q with its answer) runs ~85
    // tokens, plus header/overhead, so a complete rich guide needs ~900+. Still
    // scaled and clamped to the guide's own ceiling (REDUCE_OUTPUT_TOKENS).
    let max_tokens = (150 + 85 * items).clamp(WORKSPACE_MIN_OUTPUT_TOKENS, REDUCE_OUTPUT_TOKENS);
    GuideTargets {
        concepts,
        terms,
        questions,
        max_tokens,
    }
}

/// Single-pass prompt for when the whole (deduped) corpus fits one context
/// window: the model reads everything at once and writes the guide directly.
/// Answer the person's own request from the material (the whole document when
/// it fits, otherwise the notes taken from it). Their wording leads and any
/// shape they asked for — five bullets, a paragraph, a table — is the shape
/// that comes back.
fn build_answer_prompt(
    model_path: &str,
    source_names: &[String],
    material: &str,
    task: &str,
    from_notes: bool,
) -> String {
    let system = "You help people with documents they have shared. You do exactly what they \
        ask of the document, in the form they ask for, using only what the document says.";
    let sources = source_names.join(", ");
    let what = if from_notes {
        "NOTES TAKEN FROM THE DOCUMENT (it was too long to read in one go)"
    } else {
        "DOCUMENT"
    };
    let request = if task.trim().is_empty() {
        "Summarise this document."
    } else {
        task.trim()
    };
    let user = format!(
        "/no_think\nThe user shared: {sources}\n\nTheir request:\n{request}\n\n\
         Do exactly what they asked. If they gave a format or a length — a number of bullet \
         points, a word count, a table — follow it precisely; fewer words is fine, extra \
         sections are not. Do not write a study guide, practice questions or key terms unless \
         they asked for them. If the material does not contain what they asked for, say so \
         plainly rather than guessing.\n\n\
         {what}:\n{material}"
    );
    wrap_chat_prompt(model_path, system, &user, true)
}

/// Shrink notes that no longer fit one window, keeping every fact. Only used on
/// the way to answering a request, so it must not impose a guide's structure.
fn build_condense_prompt(model_path: &str, source_names: &[String], notes: &str) -> String {
    let system = "You condense notes without losing information.";
    let sources = source_names.join(", ");
    let user = format!(
        "/no_think\nThese notes were taken from {sources}. Rewrite them shorter: keep every \
         distinct fact, name, number and date; drop repetition and filler. Plain bullet points, \
         no headings, no commentary.\n\nNOTES:\n{notes}"
    );
    wrap_chat_prompt(model_path, system, &user, true)
}

/// Fold notes down until they fit `input_budget`, then answer the request from
/// them. Mirrors `reduce_notes`, but condenses rather than writing a guide, and
/// the final pass is the person's own request.
fn answer_from_notes<G>(
    notes: &[String],
    source_names: &[String],
    model_path: &str,
    task: &str,
    input_budget: usize,
    generate: &G,
    depth: u32,
) -> Result<String, String>
where
    G: Fn(&str, u32) -> Result<String, String>,
{
    let joined = notes.join("\n\n");
    if joined.chars().count() <= input_budget || depth >= MAX_REDUCE_DEPTH {
        let material: String = joined.chars().take(input_budget).collect();
        let prompt = build_answer_prompt(model_path, source_names, &material, task, true);
        return generate(&prompt, REDUCE_OUTPUT_TOKENS).map(|s| clean_notes(&s));
    }

    let mut condensed: Vec<String> = Vec::new();
    let mut batch = String::new();
    for note in notes {
        if !batch.is_empty() && batch.chars().count() + note.chars().count() + 2 > input_budget {
            let prompt = build_condense_prompt(model_path, source_names, &batch);
            condensed.push(generate(&prompt, REDUCE_OUTPUT_TOKENS).map(|s| clean_notes(&s))?);
            batch.clear();
        }
        if !batch.is_empty() {
            batch.push_str("\n\n");
        }
        batch.push_str(note);
    }
    if !batch.trim().is_empty() {
        let prompt = build_condense_prompt(model_path, source_names, &batch);
        condensed.push(generate(&prompt, REDUCE_OUTPUT_TOKENS).map(|s| clean_notes(&s))?);
    }

    answer_from_notes(
        &condensed,
        source_names,
        model_path,
        task,
        input_budget,
        generate,
        next_reduce_depth(notes.len(), condensed.len(), depth),
    )
}

fn build_single_pass_prompt(
    model_path: &str,
    source_names: &[String],
    material: &str,
    targets: &GuideTargets,
) -> String {
    let system = "You are an expert tutor. You build a clear, accurate, exam-ready study guide \
        for the topics in a student's material.";
    let sources = source_names.join(", ");
    let user = format!(
        "/no_think\nBuild ONE study guide in Markdown from this material (from: {sources}).\n\
         - If it contains detailed notes, organize and condense them.\n\
         - If it is a list of topics, objectives, or a \"learning list\", TEACH each listed topic: \
           explain it clearly and accurately with the key facts a student needs to know it.\n\
         Stay strictly on the topics that appear in the material — do NOT add unrelated topics.\n\
         Be concise and OBEY the section limits below: do NOT exceed any count, fewer is fine, padding is not. \
         Write ALL FOUR sections in order; never run out of room before the Practice Questions.\n\
         Sections:\n\
         1. ## Overview — 1-2 sentences, no more\n\
         2. ## Key Concepts — at most {concepts} key points, grouped by topic\n\
         3. ## Key Terms — at most {terms} `term` — definition entries; pick only the most important, and do NOT repeat concepts already covered above\n\
         4. ## Practice Questions — at most {questions} active-recall questions, each with a brief answer\n\n\
         MATERIAL:\n{material}",
        concepts = targets.concepts,
        terms = targets.terms,
        questions = targets.questions,
    );
    // Single-pass: the whole (small) doc fits one window — reasoning is pure
    // latency, so force-close the think block to write the guide immediately.
    wrap_chat_prompt(model_path, system, &user, true)
}

/// Strip stray reasoning blocks / role markers a model may emit, and trim.
fn clean_notes(raw: &str) -> String {
    let mut s = raw.to_string();
    // Remove a complete reasoning block.
    if let (Some(start), Some(end)) = (s.find("<think>"), s.find("</think>")) {
        if start < end {
            s.replace_range(start..end + "</think>".len(), "");
        }
    }
    // Backstop: an UNCLOSED <think> means the model was cut off mid-reasoning
    // (hit the token cap). Truncate from there so a partial reasoning blob can
    // never masquerade as the guide — guide_is_unusable then rejects it cleanly
    // instead of saving raw thoughts. Independent of the force-close trick.
    if let Some(start) = s.find("<think>") {
        if !s[start..].contains("</think>") {
            s.truncate(start);
        }
    }
    let s = s
        .replace("<|im_end|>", "")
        .replace("<|im_start|>", "")
        .replace("<end_of_turn>", "")
        .replace("<start_of_turn>", "");
    spanish_section_names(without_self_introduction(s.trim())).trim().to_string()
}

/// Drops an opening paragraph in which the engine introduces itself. Gemma
/// opened a Spanish study guide with "Como GreenCube, un modelo de lenguaje
/// grande desarrollado por Google DeepMind, he preparado…" (2026-10-23): not
/// part of the guide, and wrong about who made GreenCube.
fn without_self_introduction(text: &str) -> &str {
    let (first, rest) = text.split_once("\n\n").unwrap_or((text, ""));
    let lower = crate::text_safe::lower(&first);
    let introduces_itself = ["as greencube", "como greencube", "i am greencube", "i'm greencube", "soy greencube"]
        .iter()
        .any(|opening| lower.trim_start().starts_with(opening))
        || ["language model", "modelo de lenguaje", "deepmind"].iter().any(|word| lower.contains(word));
    if introduces_itself && first.chars().count() < 400 && !first.trim_start().starts_with('#') && !rest.trim().is_empty() {
        rest.trim_start()
    } else {
        text
    }
}

/// The guide's four section names come from English instructions; a Spanish
/// guide kept them in English ("## 2. Key Concepts" in a guide about the
/// Constitución, 2026-10-23). Renamed in code, only on heading lines.
fn spanish_section_names(text: &str) -> String {
    if !crate::commands::reads_as_spanish(text) {
        return text.to_string();
    }
    const NAMES: [(&str, &str); 4] = [
        ("Overview", "Resumen"),
        ("Key Concepts", "Conceptos clave"),
        ("Key Terms", "Términos clave"),
        ("Practice Questions", "Preguntas de repaso"),
    ];
    text.lines()
        .map(|line| {
            if !line.trim_start().starts_with('#') {
                return line.to_string();
            }
            NAMES.iter().fold(line.to_string(), |acc, (en, es)| acc.replace(en, es))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Fold note blocks into a single study guide, recursing in batches when they
/// exceed the input budget. Always terminates: at `MAX_REDUCE_DEPTH` it forces a
/// final truncating pass.
fn reduce_notes<G>(
    notes: &[String],
    source_names: &[String],
    model_path: &str,
    input_budget: usize,
    generate: &G,
    depth: u32,
) -> Result<String, String>
where
    G: Fn(&str, u32) -> Result<String, String>,
{
    let joined = notes.join("\n\n");
    if joined.chars().count() <= input_budget || depth >= MAX_REDUCE_DEPTH {
        let trimmed: String = if joined.chars().count() > input_budget {
            joined.chars().take(input_budget).collect()
        } else {
            joined
        };
        let prompt = build_reduce_prompt(model_path, source_names, &trimmed);
        return generate(&prompt, REDUCE_OUTPUT_TOKENS).map(|s| clean_notes(&s));
    }

    // A pass on the way to the guide merges notes, keeping every fact; only the last
    // writes the guide. Each pass wrote a whole guide (overview, terms, practice
    // questions), and the next one folded those, so facts went: "Constitución de 1931",
    // named in five places, was in neither guide of a 30 KB history text (E2B, 2026-11-04).
    let fold_prompt = |batch: &str| {
        if FOLD_AS_GUIDE.with(|on| on.get()) {
            build_reduce_prompt(model_path, source_names, batch)
        } else {
            build_condense_prompt(model_path, source_names, batch)
        }
    };
    let mut partials: Vec<String> = Vec::new();
    let mut batch = String::new();
    for note in notes {
        if !batch.is_empty() && batch.chars().count() + note.chars().count() + 2 > input_budget {
            partials.push(generate(&fold_prompt(&batch), fold_output_tokens(&batch)).map(|s| clean_notes(&s))?);
            batch.clear();
        }
        if !batch.is_empty() {
            batch.push_str("\n\n");
        }
        batch.push_str(note);
    }
    if !batch.trim().is_empty() {
        partials.push(generate(&fold_prompt(&batch), fold_output_tokens(&batch)).map(|s| clean_notes(&s))?);
    }

    reduce_notes(
        &partials,
        source_names,
        model_path,
        input_budget,
        generate,
        next_reduce_depth(notes.len(), partials.len(), depth),
    )
}

thread_local! {
    /// Set only by the probe_digest bench (DIGEST_FULL_FOLDS=1): folds write as much as
    /// the guide, as before 2026-11-04, so both can be measured from one build.
    static FULL_FOLDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set only by the probe_digest bench (DIGEST_FOLD_AS_GUIDE=1): every fold writes a
    /// whole guide, as before 2026-11-04.
    static FOLD_AS_GUIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_full_folds_for_bench(on: bool) {
    FULL_FOLDS.with(|cell| cell.set(on));
}

pub fn set_fold_as_guide_for_bench(on: bool) {
    FOLD_AS_GUIDE.with(|cell| cell.set(on));
}

/// How much a folding pass on the way to the guide may write: half of what it reads.
/// A fold that may write as much as it reads hardly shrinks the notes, so the rounds
/// go on: 13 passes of 1,200 tokens, 40 of the 50 minutes one study guide took on a
/// laptop writing 6 tokens a second (E4B, a tester's log, 2026-10-31). The last pass,
/// the guide itself, keeps its full length.
fn fold_output_tokens(batch: &str) -> u32 {
    if FULL_FOLDS.with(|on| on.get()) {
        return REDUCE_OUTPUT_TOKENS;
    }
    let read = (batch.chars().count() as f64 / 3.5) as u32;
    (read / 2).clamp(300, REDUCE_OUTPUT_TOKENS)
}

/// The depth of the next folding round. A round that folded nothing (as many
/// blocks out as in) never will: each pass writes about as much as it reads.
/// Then the final pass comes next, from what there is cut to the budget,
/// instead of rewriting the same notes until the depth limit (E4B, 2026-10-19:
/// the same 1,830-token prompt six times, nine minutes of a fifteen-minute
/// reply).
fn next_reduce_depth(blocks_in: usize, blocks_out: usize, depth: u32) -> u32 {
    if blocks_out >= blocks_in {
        MAX_REDUCE_DEPTH
    } else {
        depth + 1
    }
}

/// A guide that ran into its length limit ends at its last complete line,
/// not mid-word: "…que fueron abolidos por la Ley" was the last thing read
/// before the flashcards, in both chapters, on both engines (2026-10-19).
fn without_cut_last_line(text: &str) -> String {
    let trimmed = text.trim_end();
    let last_line = trimmed.rsplit('\n').next().unwrap_or("").trim();
    // A bullet with nothing after it ("*", "3.") or a bold label whose text never
    // came ("*   **GRP75:**") ends in a closing mark but is as cut as a half word:
    // both were the last line of a guide that ran out of room (E2B, 2026-11-04).
    // Only a list marker: a closing ``` or $$ ends with no letters too and is whole.
    let digits = last_line.chars().take_while(char::is_ascii_digit).count();
    let marker_only = ["*", "-", "+", "•"].contains(&last_line)
        || (digits > 0 && digits <= 2 && [".", ")"].contains(&&last_line[digits..]));
    let label_only = last_line.ends_with(":**") || last_line.ends_with(":*");
    let finished = last_line.is_empty()
        || last_line.starts_with('#')
        || (!marker_only
            && !label_only
            && last_line.ends_with(['.', '!', '?', ':', ')', '"', '»', '”', '*', '`', '|', ']', '$']));
    match trimmed.rfind('\n') {
        Some(at) if !finished && !trimmed[..at].trim().is_empty() => trimmed[..at].trim_end().to_string(),
        _ => trimmed.to_string(),
    }
}

/// Near-duplicate threshold: chunks whose token sets overlap this much are
/// treated as copies. Deliberately high so paraphrases (which may add detail)
/// are kept — for study material, dropping real content is worse than a repeat.
const DEDUP_JACCARD_THRESHOLD: f32 = 0.85;
/// Don't dedup very short chunks (a few shared common words would false-match).
const DEDUP_MIN_TOKENS: usize = 20;

/// Lowercase, drop punctuation, collapse whitespace — a normal form for
/// comparing chunks regardless of formatting.
fn normalize_for_dedup(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count();
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

/// True only for chunks not worth a model pass: a tiny fragment or an
/// essentially wordless line (bare page numbers, an index). Deliberately
/// conservative for STEM material — a chunk of equations or a data table is
/// mostly digits/symbols but is real study content, so we DON'T judge by the
/// digit-to-letter ratio. Anything with a couple of real words is kept; losing
/// study content is worse than an extra model pass.
fn is_low_content(chunk: &str) -> bool {
    let trimmed = chunk.trim();
    if trimmed.chars().count() < 24 {
        return true;
    }
    let real_words = trimmed
        .split_whitespace()
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .count();
    real_words < 2
}

/// Cheap CPU-only pre-pass before the (expensive) map step: drop low-content
/// chunks, then collapse near-duplicates (keeping the first occurrence) so the
/// model only distils distinct, studyable material. Returns the kept chunks and
/// how many were removed.
fn dedup_and_prefilter(chunks: Vec<(String, u32, String)>) -> (Vec<(String, u32, String)>, usize) {
    let original = chunks.len();

    let mut kept: Vec<(String, u32, String)> = Vec::new();
    let mut kept_tokens: Vec<HashSet<String>> = Vec::new();
    for (name, idx, text) in chunks {
        if is_low_content(&text) {
            continue;
        }
        let tokens: HashSet<String> = normalize_for_dedup(&text)
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if tokens.len() >= DEDUP_MIN_TOKENS
            && kept_tokens
                .iter()
                .any(|prev| jaccard(prev, &tokens) >= DEDUP_JACCARD_THRESHOLD)
        {
            continue;
        }
        kept.push((name, idx, text));
        kept_tokens.push(tokens);
    }

    let removed = original - kept.len();
    (kept, removed)
}

// ---- Interactive "workspace" artifact -------------------------------------
//
// The frontend already renders a `<greencube_artifact>` block of type
// "workspace" (study plan + flashcards + quiz) interactively. As a final step
// we try to upgrade the Markdown study guide into that artifact. It's a strict
// JSON ask, which small models can fumble — so we parse + validate, and on any
// failure fall back to the Markdown guide. Worst case is the current behaviour;
// best case is an interactive workspace, reusing the existing renderer.
//
// SWITCHED OFF since 2026-09-10 (WORKSPACE_PASS_ENABLED): the guide now ends
// with only the flashcards or quiz the request asked for (see finish_guide).

const ARTIFACT_OPEN: &str = "<greencube_artifact>";
const ARTIFACT_CLOSE: &str = "</greencube_artifact>";
/// Output-token ceiling for the workspace pass on RICH material (full artifact).
const WORKSPACE_OUTPUT_TOKENS: u32 = 1_900;
/// Output-token floor for THIN material — enough for a minimal real guide, but
/// low enough that a 40-word doc can't be padded into ~790 tokens of scaffolding
/// (the dominant cost on tiny docs). The cap scales between the two with size.
const WORKSPACE_MIN_OUTPUT_TOKENS: u32 = 400;

#[derive(serde::Deserialize)]
struct InWorkspace {
    title: Option<String>,
    summary: Option<String>,
    plan: Option<Vec<InChecklistItem>>,
    cards: Option<Vec<InCard>>,
    questions: Option<Vec<InQuiz>>,
}
#[derive(serde::Deserialize)]
struct InChecklistItem {
    text: Option<String>,
}
#[derive(serde::Deserialize)]
struct InCard {
    front: Option<String>,
    back: Option<String>,
}
#[derive(serde::Deserialize)]
struct InQuiz {
    question: Option<String>,
    choices: Option<Vec<String>>,
    #[serde(rename = "answerIndex", alias = "answer_index", alias = "answer")]
    answer_index: Option<i64>,
    explanation: Option<String>,
}

#[derive(Serialize)]
struct OutWorkspace {
    #[serde(rename = "type")]
    kind: &'static str,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    plan: Vec<OutChecklistItem>,
    cards: Vec<OutCard>,
    questions: Vec<OutQuiz>,
}
#[derive(Serialize)]
struct OutChecklistItem {
    text: String,
}
#[derive(Serialize)]
struct OutCard {
    front: String,
    back: String,
}
#[derive(Serialize)]
struct OutQuiz {
    question: String,
    choices: Vec<String>,
    #[serde(rename = "answerIndex")]
    answer_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    explanation: Option<String>,
}

/// How big the workspace artifact should be, scaled to how much source material
/// there is. A 40-word doc shouldn't be padded into a 6-step/6-card/4-question
/// artifact — that fixed scaffolding is ~790 generated tokens of pure latency
/// from almost no source. A textbook dump, by contrast, earns the full
/// structure. We scale on alphanumeric SOURCE characters (a direct measure of
/// how much there is to study — robust on both the single-pass and map-reduce
/// paths) with a sane floor so a thin doc still yields a real, if short, guide,
/// and a ceiling so a huge dump stays bounded.
struct WorkspaceTargets {
    plan: usize,
    cards: usize,
    questions: usize,
    max_tokens: u32,
}

fn workspace_targets(source_alnum: usize) -> WorkspaceTargets {
    // base + one more item per N source chars, clamped to [floor, ceiling].
    // Floors raised: a set of 3 flashcards feels broken and cheap. Even a thin
    // note has ~8 distinct terms worth a card; scale up generously from there so
    // the deck feels worth keeping. Padding is avoided by the prompt telling the
    // model to make ONE card per real concept, not to pad to the number.
    let plan = (3 + source_alnum / 1_500).clamp(3, 7);
    let cards = (8 + source_alnum / 500).clamp(8, 18);
    let questions = (4 + source_alnum / 1_000).clamp(4, 12);
    let items = (plan + cards + questions) as u32;
    // Recalibrated up from 120+55/item. The 55 was set when quiz choices were
    // cheap placeholders ("a","b","c","d"); since the real-option fix each
    // question carries 3-4 full subject-matter choices + an explanation (~2-3x
    // the tokens), so 55 truncated the JSON mid-quiz on rich docs. 80/item lets
    // the full artifact (cards + a real labelled quiz) fit. Still scaled + clamped.
    let max_tokens = (140 + 80 * items).clamp(WORKSPACE_MIN_OUTPUT_TOKENS, WORKSPACE_OUTPUT_TOKENS);
    WorkspaceTargets {
        plan,
        cards,
        questions,
        max_tokens,
    }
}

fn build_workspace_prompt(model_path: &str, guide: &str, targets: &WorkspaceTargets) -> String {
    let system = "You convert a study guide into a structured study workspace as STRICT JSON. \
        You output only the JSON object — no prose, no code fences.";
    let user = format!(
        "/no_think\nConvert the study guide below into a JSON object with EXACTLY these fields:\n\
         {{\n\
         \"type\": \"workspace\",\n\
         \"title\": \"<short title>\",\n\
         \"summary\": \"<one sentence>\",\n\
         \"plan\": [{{\"text\": \"<a revision step>\"}}],\n\
         \"cards\": [{{\"front\": \"<term or question>\", \"back\": \"<answer>\"}}],\n\
         \"questions\": [{{\"question\": \"<q>\", \"choices\": [\"<real option>\", \"<real option>\", \"<real option>\", \"<real option>\"], \"answerIndex\": 0, \"explanation\": \"<why>\"}}]\n\
         }}\n\
         Aim for a FULL, useful set: about {plan} plan step(s), {cards} flashcard(s), and {questions} question(s). \
         Make one flashcard for EACH distinct key term, definition, or concept in the guide — cover them all, that is what makes the deck worth keeping. \
         Only fall short of these numbers if the guide genuinely has fewer real concepts; never invent facts or repeat a card to pad.\n\
         For EACH question write 3-4 real answer options drawn from the subject matter: exactly one correct and the rest plausible but wrong. \
         NEVER output letter or filler placeholders like \"a\", \"b\", \"option 1\" — write the actual subject-matter options in full. \
         answerIndex is the 0-based index of the correct option. Use only facts from the guide. \
         Output ONLY the JSON object.\n\n\
         STUDY GUIDE:\n{guide}",
        plan = targets.plan,
        cards = targets.cards,
        questions = targets.questions,
    );
    // Pure JSON structuring (no reasoning needed) — force-close think so the
    // model emits the object directly. Runs only when WORKSPACE_PASS_ENABLED.
    wrap_chat_prompt(model_path, system, &user, true)
}

/// Slice out the first balanced-looking JSON object (first `{` … last `}`),
/// tolerating prose or code fences the model wraps around it.
fn extract_json_object(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let end = s.rfind('}')?;
    if end > start {
        Some(&s[start..=end])
    } else {
        None
    }
}

/// Ask the model to structure the guide into a workspace artifact, validate it,
/// and return the `<greencube_artifact>…</greencube_artifact>` block. Returns
/// None on any failure so the caller can keep the Markdown guide.
fn try_build_workspace_artifact<G>(
    model_path: &str,
    guide: &str,
    source_alnum: usize,
    generate: &G,
) -> Option<String>
where
    G: Fn(&str, u32) -> Result<String, String>,
{
    let targets = workspace_targets(source_alnum);
    let raw = generate(
        &build_workspace_prompt(model_path, guide, &targets),
        targets.max_tokens,
    )
    .ok()?;
    let parsed: InWorkspace = serde_json::from_str(extract_json_object(&raw)?).ok()?;

    // Trim accepted items to the size-scaled targets so the artifact actually
    // shrinks for thin docs even when the model over-produces.
    let plan: Vec<OutChecklistItem> = parsed
        .plan
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| {
            let text = i.text?.trim().to_string();
            (!text.is_empty()).then_some(OutChecklistItem { text })
        })
        .take(targets.plan)
        .collect();
    let cards = valid_cards(parsed.cards, targets.cards);
    let questions = valid_questions(parsed.questions, targets.questions);

    if plan.is_empty() || cards.is_empty() || questions.is_empty() {
        return None;
    }

    let title = parsed
        .title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Study guide".to_string());
    let summary = parsed
        .summary
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let artifact = OutWorkspace {
        kind: "workspace",
        title,
        summary,
        plan,
        cards,
        questions,
    };
    let json = serde_json::to_string(&artifact).ok()?;
    Some(format!("{ARTIFACT_OPEN}{json}{ARTIFACT_CLOSE}"))
}

/// The workspace (plan + flashcards + quiz bundled into one artifact) is switched
/// off. It cost up to 1,900 output tokens, four to five minutes on a CPU laptop, to
/// build three things when the request usually asked for one. The code stays so
/// turning it back on is one line, and the frontend still opens the workspaces
/// already saved in people's chats.
const WORKSPACE_PASS_ENABLED: bool = false;

/// Which extras the request itself asked for, on top of the written guide.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StudyExtras {
    pub flashcards: bool,
    pub quiz: bool,
}

/// Read the user's own words for flashcards or a quiz. Typos count, because people
/// type fast. A plain "help me study these" asks for neither and gets the guide
/// alone, with no extra model call.
pub fn requested_extras(task: &str) -> StudyExtras {
    let lower = crate::text_safe::lower(&task);
    const CARD_CUES: &[&str] = &[
        "flashcard",
        "flash card",
        "flashcar",
        "falshcard",
        "flascard",
        "flip card",
        "tarjetas de estudio",
        "tarjetas de memoria",
        "tarjetas de repaso",
        "tarjetas con",
        "tarjetas sobre",
    ];
    const QUIZ_CUES: &[&str] = &[
        "quiz",
        "test me",
        "practice question",
        "practice test",
        "mock test",
        "mock exam",
        "cuestionario",
        "preguntas tipo test",
        "examen de prueba",
    ];
    StudyExtras {
        flashcards: CARD_CUES.iter().any(|cue| lower.contains(cue)),
        // "Hazme un test de 10 preguntas" — but not "test de embarazo".
        quiz: QUIZ_CUES.iter().any(|cue| lower.contains(cue))
            || (lower.contains("test") && lower.contains("pregunta")),
    }
}

#[derive(serde::Deserialize)]
struct InExtras {
    title: Option<String>,
    cards: Option<Vec<InCard>>,
    questions: Option<Vec<InQuiz>>,
}
#[derive(Serialize)]
struct OutFlashcards {
    #[serde(rename = "type")]
    kind: &'static str,
    title: String,
    cards: Vec<OutCard>,
}
#[derive(Serialize)]
struct OutQuizArtifact {
    #[serde(rename = "type")]
    kind: &'static str,
    title: String,
    questions: Vec<OutQuiz>,
}

/// Keep only complete flashcards, at most `max` of them.
fn valid_cards(cards: Option<Vec<InCard>>, max: usize) -> Vec<OutCard> {
    cards
        .unwrap_or_default()
        .into_iter()
        .filter_map(|c| {
            let front = c.front?.trim().to_string();
            let back = c.back?.trim().to_string();
            (!front.is_empty() && !back.is_empty()).then_some(OutCard { front, back })
        })
        .take(max)
        .collect()
}

/// Keep only answerable questions (at least two real choices and a correct index in
/// range), at most `max` of them.
fn valid_questions(questions: Option<Vec<InQuiz>>, max: usize) -> Vec<OutQuiz> {
    questions
        .unwrap_or_default()
        .into_iter()
        .filter_map(|q| {
            let question = q.question?.trim().to_string();
            let choices: Vec<String> = q
                .choices?
                .into_iter()
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            let idx = q.answer_index?;
            if question.is_empty() || choices.len() < 2 || idx < 0 || idx as usize >= choices.len()
            {
                return None;
            }
            let explanation = q
                .explanation
                .map(|e| e.trim().to_string())
                .filter(|e| !e.is_empty());
            Some(OutQuiz {
                question,
                choices,
                answer_index: idx as usize,
                explanation,
            })
        })
        .take(max)
        .collect()
}

fn build_extras_prompt(
    model_path: &str,
    guide: &str,
    extras: StudyExtras,
    cards: usize,
    questions: usize,
) -> String {
    let system = "You turn a study guide into study material as STRICT JSON. \
        You output only the JSON object, with no prose and no code fences.";
    let mut fields = vec!["\"title\": \"<short title>\"".to_string()];
    let mut wanted = Vec::new();
    if extras.flashcards {
        fields.push(
            "\"cards\": [{\"front\": \"<term or question>\", \"back\": \"<answer>\"}]".into(),
        );
        wanted.push(format!(
            "about {cards} flashcard(s), one for EACH distinct key term, definition, or concept"
        ));
    }
    if extras.quiz {
        fields.push(
            "\"questions\": [{\"question\": \"<q>\", \"choices\": [\"<real option>\", \
             \"<real option>\", \"<real option>\", \"<real option>\"], \"answerIndex\": 0, \
             \"explanation\": \"<why>\"}]"
                .into(),
        );
        wanted.push(format!("about {questions} multiple-choice question(s)"));
    }
    let mut user = format!(
        "/no_think\nTurn the study guide below into a JSON object with EXACTLY these fields:\n\
         {{\n{}\n}}\n\
         Make {}. Only fall short if the guide genuinely has fewer real concepts; never invent \
         facts or repeat an item to pad.\n",
        fields.join(",\n"),
        wanted.join(" and ")
    );
    if extras.quiz {
        user.push_str(
            "For EACH question write 3-4 real answer options drawn from the subject matter: \
             exactly one correct and the rest plausible but wrong. NEVER output letter or filler \
             placeholders like \"a\", \"b\", \"option 1\"; write the actual options in full. \
             answerIndex is the 0-based index of the correct option.\n",
        );
    }
    user.push_str("Use only facts from the guide. Output ONLY the JSON object.\n\nSTUDY GUIDE:\n");
    user.push_str(guide);
    // Pure JSON structuring, so force-close think: the model emits the object directly.
    wrap_chat_prompt(model_path, system, &user, true)
}

/// Build only the flashcards and/or quiz the request asked for, validated exactly as
/// the workspace was, as ordinary artifacts the app already shows. Empty on any
/// failure, so the written guide still stands on its own.
fn try_build_requested_extras<G>(
    model_path: &str,
    guide: &str,
    source_alnum: usize,
    extras: StudyExtras,
    generate: &G,
) -> Vec<String>
where
    G: Fn(&str, u32) -> Result<String, String>,
{
    if !extras.flashcards && !extras.quiz {
        return Vec::new();
    }
    let targets = workspace_targets(source_alnum);
    let cards = if extras.flashcards { targets.cards } else { 0 };
    let questions = if extras.quiz { targets.questions } else { 0 };
    let max_tokens = (140 + 80 * (cards + questions) as u32)
        .clamp(WORKSPACE_MIN_OUTPUT_TOKENS, WORKSPACE_OUTPUT_TOKENS);
    let prompt = build_extras_prompt(model_path, guide, extras, cards, questions);
    let Ok(raw) = generate(&prompt, max_tokens) else {
        return Vec::new();
    };
    let Some(parsed) =
        extract_json_object(&raw).and_then(|json| serde_json::from_str::<InExtras>(json).ok())
    else {
        return Vec::new();
    };
    let title = parsed
        .title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Study guide".to_string());

    let mut blocks = Vec::new();
    if extras.flashcards {
        let cards = valid_cards(parsed.cards, cards);
        if !cards.is_empty() {
            let artifact = OutFlashcards {
                kind: "flashcards",
                title: title.clone(),
                cards,
            };
            if let Ok(json) = serde_json::to_string(&artifact) {
                blocks.push(format!("{ARTIFACT_OPEN}{json}{ARTIFACT_CLOSE}"));
            }
        }
    }
    if extras.quiz {
        let questions = valid_questions(parsed.questions, questions);
        if !questions.is_empty() {
            let artifact = OutQuizArtifact {
                kind: "quiz",
                title,
                questions,
            };
            if let Ok(json) = serde_json::to_string(&artifact) {
                blocks.push(format!("{ARTIFACT_OPEN}{json}{ARTIFACT_CLOSE}"));
            }
        }
    }
    blocks
}

/// The last step on both paths: the written guide, followed by only the extras the
/// request asked for.
fn finish_guide<G>(
    model_path: &str,
    guide: String,
    source_alnum: usize,
    extras: StudyExtras,
    generate: &G,
) -> String
where
    G: Fn(&str, u32) -> Result<String, String>,
{
    if WORKSPACE_PASS_ENABLED {
        return try_build_workspace_artifact(model_path, &guide, source_alnum, generate)
            .unwrap_or(guide);
    }
    let guide = without_cut_last_line(&guide);
    // A quiz they asked for already tests them; otherwise a guide that ran out of
    // room before its questions gets them from a short pass of its own.
    let guide = if extras.quiz || has_practice_questions(&guide) {
        guide
    } else {
        with_practice_questions(model_path, guide, source_alnum, generate)
    };
    let blocks = try_build_requested_extras(model_path, &guide, source_alnum, extras, generate);
    if blocks.is_empty() {
        guide
    } else {
        format!("{guide}\n\n{}", blocks.join("\n\n"))
    }
}

/// Flashcards asked of a document are answered from it in one pass (a request with a
/// shape is a task, 2026-10-23), and the engine writes them as "**Term:** definition"
/// lines. Those lines were all the student got: "Hazme tarjetas de estudio de este tema"
/// came back as a bullet list, no card to turn over (E2B, robot, 2026-11-05). The lines
/// become the card in code, with no pass of their own; sub-points join the back. Fewer
/// than three such lines and the answer stays as written.
fn with_flashcards_card(answer: String, extras: StudyExtras) -> String {
    if !extras.flashcards || answer.contains(ARTIFACT_OPEN) {
        return answer;
    }
    // A card being built: "**Term:** definition" lines (sub-bullets join the back), or
    // a bold label line followed by plain bullets (2026-11-05, E2B: "**Tarjeta 1:
    // Proclamación**" and seven facts), whose facts are split over several cards so the
    // back never overflows the card.
    struct Draft {
        front: String,
        pieces: Vec<String>,
        // A "**Pregunta:**" line waiting for its "**Respuesta:**".
        asking: bool,
        // The front is a whole question, so it may be longer than a term.
        question: bool,
    }
    // "- **Pregunta:** ¿…?" then "- **Respuesta:** …" (or Front/Back, Question/Answer)
    // is one card, not two cards called "Pregunta" and "Respuesta" (review, 2026-11-05).
    // A lone letter ("**A:**") is an answer only right after a question: it is also a
    // gene, a point or a variable.
    let role = |label: &str| -> Option<bool> {
        let word = label.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace()).to_lowercase();
        if ["pregunta", "question", "front", "anverso", "frente"].contains(&word.as_str()) {
            Some(true)
        } else if ["respuesta", "answer", "back", "reverso", "dorso", "a", "r"].contains(&word.as_str()) {
            Some(false)
        } else {
            None
        }
    };
    // "Front: What is X? Back: Y" on one line.
    let inline_answer = |text: &str| -> (String, Option<String>) {
        let lower = crate::text_safe::lower(&text);
        let found = [" back:", " respuesta:", " answer:", " reverso:", " dorso:"]
            .iter()
            .filter_map(|w| lower.find(w).map(|at| (at, w.len())))
            .min();
        match found {
            Some((at, len)) if text.is_char_boundary(at) && text.is_char_boundary(at + len) => {
                let answer = text[at + len..].trim().to_string();
                (text[..at].trim().to_string(), (!answer.is_empty()).then_some(answer))
            }
            _ => (text.to_string(), None),
        }
    };
    let plain = |s: &str| s.replace("**", "").trim().to_string();
    // "**Tarjeta 2: La Constitución**" or "### Card 3" on a line of its own.
    let label_of = |t: &str| -> Option<String> {
        let t = t.trim();
        let inner = if let Some(h) = t.strip_prefix('#') {
            h.trim_start_matches('#').trim()
        } else {
            t.strip_prefix("**")?.strip_suffix(':').unwrap_or(t.strip_prefix("**")?).strip_suffix("**")?
        };
        (!inner.is_empty() && !inner.contains("**")).then(|| plain(inner.trim_end_matches(':')))
    };
    // "Tarjeta 1: Proclamación" names the card "Proclamación"; "Tarjeta 1" alone, nothing.
    let numbered_name = |label: &str| -> Option<String> {
        let lower = crate::text_safe::lower(&label);
        let rest = ["tarjeta ", "flashcard ", "card ", "ficha "]
            .iter()
            .find_map(|w| lower.starts_with(w).then(|| label.get(w.len()..)).flatten())
            .filter(|r| r.starts_with(|c: char| c.is_ascii_digit()))
            .map(|r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
        rest.map(|r| r.trim_start_matches(|c: char| c == ':' || c == '.' || c == '-' || c == '–' || c.is_whitespace()).to_string())
    };
    let without_number = |label: &str| numbered_name(label).unwrap_or_else(|| label.to_string());
    let mut drafts: Vec<Draft> = Vec::new();
    let mut intro: Vec<&str> = Vec::new();
    let mut rest: Vec<&str> = Vec::new();
    // A label line waiting to see what follows it: bullets make it a card, text keeps
    // it as a heading, and nothing (another label, the end) drops it.
    let mut label: Option<(&str, Option<usize>)> = None;
    // "Tarjeta 1: El Gobierno" over "**Primer intento:**" lines: the fronts say whose
    // attempt (Qwen, 2026-11-05: "Primer intento" alone could not be answered).
    let mut topic: Option<String> = None;
    for line in answer.lines() {
        let indent = line.len() - line.trim_start().len();
        let t = line.trim_start();
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        let item = t
            .strip_prefix("* ")
            .or_else(|| t.strip_prefix("- "))
            .or_else(|| (digits > 0 && t[digits..].starts_with(". ")).then(|| &t[digits + 2..]));
        let Some(item) = item.map(str::trim) else {
            if label_of(t).is_some() {
                label = Some((line, None));
                topic = None;
                continue;
            }
            if t.is_empty() {
                if drafts.is_empty() && label.is_none() {
                    intro.push(line);
                }
                continue;
            }
            let side = if drafts.is_empty() { &mut intro } else { &mut rest };
            if let Some((held, None)) = label.take() {
                side.push(held);
            }
            side.push(line);
            continue;
        };
        if indent < 2 {
            if let Some(after) = item.strip_prefix("**") {
                if let Some(end) = after.find("**") {
                    let front = plain(after[..end].trim().trim_end_matches(':'));
                    let back = plain(after[end + 2..].trim_start().trim_start_matches(':'));
                    match role(&front) {
                        Some(false) if drafts.last().is_some_and(|d| d.asking) => {
                            let last = drafts.last_mut().expect("checked");
                            last.asking = false;
                            if !back.is_empty() {
                                last.pieces.push(back);
                            }
                            continue;
                        }
                        Some(true) if front.chars().count() > 1 && !back.is_empty() => {
                            let (question, answer) = inline_answer(&back);
                            let asking = answer.is_none();
                            drafts.push(Draft { front: question, pieces: answer.into_iter().collect(), asking, question: true });
                            continue;
                        }
                        _ => {}
                    }
                    if !front.is_empty() {
                        // A label over "**Term:**" lines only groups them.
                        if let Some((held, None)) = label.take() {
                            topic = label_of(held).and_then(|l| numbered_name(&l)).filter(|name| !name.is_empty());
                        }
                        let front = match &topic {
                            Some(name) if name.chars().count() + front.chars().count() < 78 => format!("{name}: {front}"),
                            _ => front,
                        };
                        drafts.push(Draft { front, pieces: vec![back].into_iter().filter(|b| !b.is_empty()).collect(), asking: false, question: false });
                        continue;
                    }
                }
            }
            if let Some((held, card)) = label {
                let at = match card {
                    Some(at) => Some(at),
                    None => {
                        let front = without_number(&label_of(held).unwrap_or_default());
                        (!front.is_empty()).then(|| {
                            drafts.push(Draft { front, pieces: Vec::new(), asking: false, question: false });
                            drafts.len() - 1
                        })
                    }
                };
                if let Some(at) = at {
                    label = Some((held, Some(at)));
                    let piece = plain(item);
                    if !piece.is_empty() {
                        drafts[at].pieces.push(piece);
                    }
                    continue;
                }
            }
        }
        match drafts.last_mut() {
            Some(last) if indent >= 2 => {
                let piece = plain(item);
                if !piece.is_empty() {
                    last.pieces.push(piece);
                }
            }
            _ => rest.push(line),
        }
    }
    // About 300 characters fill a card at its smallest text size.
    const ROOM: usize = 300;
    let mut cards: Vec<OutCard> = Vec::new();
    // What cannot be a card stays in the answer as written, rather than vanish.
    let mut left: Vec<String> = Vec::new();
    for draft in drafts {
        if draft.front.chars().count() > if draft.question { 200 } else { 80 } || draft.pieces.is_empty() {
            left.push(if draft.pieces.is_empty() {
                format!("- {}", draft.front)
            } else {
                format!("- **{}:** {}", draft.front, draft.pieces.join("; "))
            });
            continue;
        }
        let mut parts: Vec<String> = Vec::new();
        for piece in draft.pieces {
            match parts.last_mut() {
                Some(last) if last.chars().count() + piece.chars().count() + 1 <= ROOM => {
                    last.push('\n');
                    last.push_str(&piece);
                }
                _ => parts.push(piece),
            }
        }
        let count = parts.len();
        for (i, back) in parts.into_iter().enumerate() {
            let front = if count > 1 { format!("{} ({}/{count})", draft.front, i + 1) } else { draft.front.clone() };
            cards.push(OutCard { front, back });
        }
    }
    if cards.len() < 3 {
        return answer;
    }
    let title = if written_in_spanish(&answer) { "Tarjetas de estudio" } else { "Flashcards" };
    let Ok(json) = serde_json::to_string(&OutFlashcards { kind: "flashcards", title: title.to_string(), cards }) else {
        return answer;
    };
    let before = intro.join("\n").trim().to_string();
    let after = left.iter().map(String::as_str).chain(rest.iter().copied()).collect::<Vec<_>>().join("\n").trim().to_string();
    [before, format!("{ARTIFACT_OPEN}{json}{ARTIFACT_CLOSE}"), after]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The guide's questions section, with at least one question under it.
fn has_practice_questions(guide: &str) -> bool {
    let mut in_section = false;
    for line in guide.lines().map(str::trim) {
        if line.starts_with('#') {
            let heading = line.to_lowercase();
            in_section = ["practice", "question", "pregunta", "repaso"].iter().any(|w| heading.contains(w));
        } else if in_section && (line.contains('?') || starts_list_item(line)) {
            // "1. Explain the role of ATP." asks too, without a question mark.
            return true;
        }
    }
    false
}

/// Every guide of 2026-11-04 (E2B and Qwen, English and Spanish) spent its 1,200
/// tokens on Key Concepts and ended before the Practice Questions, the part a
/// student tests themselves with. Rather than more room for every guide, the ones
/// that ran short get the questions from the finished guide in one short pass: the
/// guide is read once more (fast) and a few hundred tokens written. Nothing changes
/// when the pass fails or writes no questions.
fn with_practice_questions<G>(model_path: &str, guide: String, source_alnum: usize, generate: &G) -> String
where
    G: Fn(&str, u32) -> Result<String, String>,
{
    let count = guide_targets(source_alnum).questions.min(6);
    let mut system = "You are an expert tutor writing active-recall questions on a study guide.".to_string();
    let guide_lang = if REPLY_LANG.with(std::cell::Cell::get) == crate::app_lang::Lang::En {
        if written_in_spanish(&guide) {
            crate::app_lang::Lang::Es
        } else {
            crate::app_lang::of(&guide)
        }
    } else {
        crate::app_lang::Lang::En
    };
    if let Some(instr) = reply_language_instruction(guide_lang) {
        system.push_str(instr);
    }
    let user = format!(
        "/no_think\nWrite {count} practice questions on this study guide, each followed by a brief \
         answer, as a numbered Markdown list. Use only facts from the guide. Output only the list.\n\n\
         STUDY GUIDE:\n{guide}"
    );
    let prompt = wrap_chat_prompt(model_path, &system, &user, true);
    let Ok(raw) = generate(&prompt, (80 + 70 * count as u32).min(500)) else {
        return guide;
    };
    // Only the list: anything before the first item and the engine's own headings go.
    let list = without_cut_last_line(&clean_notes(&raw))
        .lines()
        .skip_while(|line| !starts_list_item(line))
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    if !list.contains('?') {
        return guide;
    }
    let guide = without_empty_last_heading(&guide);
    let numbered = guide.lines().any(|line| line.trim_start().starts_with("## 1."));
    let heading = if numbered { "## 4. Practice Questions" } else { "## Practice Questions" };
    spanish_section_names(&format!("{guide}\n\n{heading}\n\n{}", list.trim()))
}

/// More Spanish small words than English ones: a long English guide has a "de"
/// or an "en" somewhere, so two Spanish words are not enough here.
fn written_in_spanish(text: &str) -> bool {
    const ES: &[&str] = &["que", "el", "la", "los", "las", "de", "del", "es", "y", "en", "un", "una", "por", "para", "con", "se"];
    const EN: &[&str] = &["the", "of", "and", "is", "are", "to", "in", "a", "with", "that", "for"];
    let plain = crate::routing::normalize(text);
    let count = |list: &[&str]| plain.split_whitespace().filter(|w| list.contains(w)).count();
    count(ES) > count(EN)
}

fn starts_list_item(line: &str) -> bool {
    let line = line.trim_start();
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    (digits > 0 && line[digits..].starts_with(['.', ')'])) || line.starts_with("- ") || line.starts_with("* ")
}

/// A heading left with nothing under it at the end of a cut guide ("## 3. Key
/// Terms" written a second time, then the limit) is dropped, so the questions
/// don't follow an empty section.
fn without_empty_last_heading(guide: &str) -> String {
    let mut text = guide.trim_end().to_string();
    while let Some(at) = text.rfind('\n') {
        if !text[at..].trim_start().starts_with('#') {
            break;
        }
        text.truncate(at);
        text = text.trim_end().to_string();
    }
    text
}

/// A map-step note that carries no real content — the model's "(no notes)"
/// refusal in any phrasing, or something too short to be useful. Robust to
/// punctuation/case variants so the internal sentinel never leaks downstream.
fn note_is_empty_or_refusal(note: &str) -> bool {
    let t = note.trim().to_lowercase();
    t.chars().filter(|c| c.is_alphanumeric()).count() < 8
        || t.contains("no notes")
        || t.contains("no studyable")
        || t.contains("no study-able")
        || t.contains("no readable")
        || t.contains("no relevant content")
}

/// True when the finished guide isn't worth showing — empty, a leaked refusal,
/// or too thin to be a real study guide. We return a clear message instead of
/// emitting garbage like "(no notes)".
fn guide_is_unusable(guide: &str) -> bool {
    let t = guide.trim();
    let lower = crate::text_safe::lower(&t);
    t.chars().filter(|c| c.is_alphanumeric()).count() < 60
        || lower.starts_with("(no notes")
        || lower == "no notes"
}

/// An answer is only unusable when there is nothing in it. The guide's bar —
/// at least 60 letters — would throw away correct short answers: "five bullets"
/// can be forty words, and "does it mention Paris?" can be "No." Found by the
/// test for this path, before anyone met the study-guide error for asking a
/// yes-or-no question.
fn answer_is_unusable(answer: &str) -> bool {
    answer.trim().is_empty()
}

fn unreadable_document_error(source_names: &[String]) -> String {
    let sources = if source_names.is_empty() {
        "the uploaded files".to_string()
    } else {
        source_names.join(", ")
    };
    format!(
        "I couldn't get a usable answer out of {sources}. The text may not have extracted \
         cleanly (a scanned page, for example). Try pasting the part you need, or ask again."
    )
}

fn unusable_guide_error(source_names: &[String]) -> String {
    let sources = if source_names.is_empty() {
        "the uploaded files".to_string()
    } else {
        source_names.join(", ")
    };
    format!(
        "I couldn't build a study guide from {sources} — there wasn't enough readable detail to \
         study from. This usually means the file is a short topic/objectives list, a scanned \
         image, or didn't extract cleanly. Try the actual notes or textbook pages with real content."
    )
}

/// Run the full intake: chunk every source, map each chunk to notes, reduce the
/// notes into a study guide. `generate(prompt, max_tokens)` runs the model;
/// `progress` is called as work proceeds so the UI can show movement. `task` is
/// what the user typed with the files; it decides whether flashcards or a quiz
/// follow the guide (see `requested_extras`).
pub fn build_digest<G, P>(
    sources: &[StudySource],
    task: &str,
    goal: DigestGoal,
    model_path: &str,
    context_size: u32,
    generate: G,
    progress: P,
) -> Result<StudyDigest, String>
where
    G: Fn(&str, u32) -> Result<String, String>,
    P: Fn(IngestProgress),
{
    build_digest_measured(sources, task, goal, model_path, context_size, 2.0, generate, progress)
}

/// `build_digest`, with the material's measured `chars_per_token`.
#[allow(clippy::too_many_arguments)]
pub fn build_digest_measured<G, P>(
    sources: &[StudySource],
    task: &str,
    goal: DigestGoal,
    model_path: &str,
    context_size: u32,
    chars_per_token: f64,
    generate: G,
    progress: P,
) -> Result<StudyDigest, String>
where
    G: Fn(&str, u32) -> Result<String, String>,
    P: Fn(IngestProgress),
{
    let detected = crate::app_lang::of(task);
    let reply_lang = if detected == crate::app_lang::Lang::En && crate::commands::reads_as_spanish(task) {
        crate::app_lang::Lang::Es
    } else {
        detected
    };
    REPLY_LANG.with(|cell| cell.set(reply_lang));
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            REPLY_LANG.with(|cell| cell.set(crate::app_lang::Lang::En));
        }
    }
    let _reset = Reset;
    // Pieces, notes and their folding stay at 2 characters a token. Cut to the
    // engine's real count — bigger pieces, or the notes folded in one go —
    // the study guides came 4-5x faster but lost what a dense text opens with:
    // a biology guide dropped the membranes, cristae and matrix, 10 facts of
    // 14 down to 3-7 (E2B, 2026-10-07). Only the passages below use the count.
    let map_tokens = MAP_OUTPUT_TOKENS;
    let map_budget = chunk_char_budget(context_size, map_tokens);
    let extras = requested_extras(task);

    // Chunk every source, tagging each chunk with its origin.
    let mut all_chunks: Vec<(String, u32, String)> = Vec::new();
    for src in sources {
        for (i, chunk) in chunk_document(&src.text, map_budget)
            .into_iter()
            .enumerate()
        {
            all_chunks.push((src.name.clone(), i as u32, chunk));
        }
    }
    // Cheap pre-pass: drop page furniture and collapse near-duplicate chunks
    // (e.g. slides that copy the textbook) so the model spends its passes only
    // on distinct, studyable content.
    let (mut all_chunks, removed) = dedup_and_prefilter(all_chunks);
    if removed > 0 {
        log::info!("study intake: pre-filter dropped {removed} redundant/low-content chunk(s)");
    }
    // A specific question about a document too long to read at once: answer
    // it in one pass from the paragraphs that hold its rarest words.
    if goal == DigestGoal::AnswerTask
        && !asks_to_read_everything(task)
        && !asks_for_an_overview(task)
        && !PASSAGES_OFF.with(|off| off.get())
    {
        let mut budget = chunk_char_budget_at(context_size, answer_output_tokens(task, context_size), chars_per_token);
        // Whatever the window. With room for the whole file (E2B at 16,384) this was
        // skipped for notes on all of it: 116 s, and the fact asked for was not in
        // the notes (robot, 2026-10-31).
        for attempt in 0..2 {
            if let Some(passages) = select_passages(&all_chunks, task, budget) {
                log::info!("study intake: answering from {} characters of passages", passages.chars().count());
                let source_names: Vec<String> = sources.iter().map(|s| s.name.clone()).collect();
                progress(IngestProgress {
                    stage: "reducing".to_string(),
                    current: 0,
                    total: 1,
                    detail: "Writing your answer".to_string(),
                });
                let prompt = build_answer_prompt(model_path, &source_names, &passages, task, false);
                // Text denser than the sample measured (a chat's dates and times) can still
                // be too long for the window: once more with the room it says is left.
                let written = match generate(&prompt, answer_output_tokens(task, context_size)) {
                    Err(error) if attempt == 0 && error.contains("Prompt is too long") => {
                        let numbers: Vec<usize> = error.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
                        let scale = match numbers.as_slice() {
                            [prompt_tokens, window, ..] if *prompt_tokens > 0 => (*window as f64 / *prompt_tokens as f64 * 0.7).min(0.7),
                            _ => 0.5,
                        };
                        budget = ((budget as f64) * scale) as usize;
                        log::warn!("study intake: passages too long for the window; again with {budget} characters");
                        continue;
                    }
                    other => other?,
                };
                let mut answer = clean_notes(&written);
                if answer_is_unusable(&answer) {
                    return Err(unreadable_document_error(&source_names));
                }
                answer.push_str(skimmed_note(task));
                progress(IngestProgress {
                    stage: "done".to_string(),
                    current: 1,
                    total: 1,
                    detail: "Done".to_string(),
                });
                return Ok(StudyDigest {
                    guide_markdown: with_flashcards_card(answer, extras),
                    source_names,
                    chunk_count: all_chunks.len() as u32,
                });
            }
        }
    }
    // A question about the document, not a study guide: read what answers it.
    let mut skimmed = false;
    if goal == DigestGoal::AnswerTask {
        let before = all_chunks.len();
        let (kept, left_out) = select_chunks_for_task(all_chunks, task, ANSWER_TASK_MAX_CHUNKS);
        all_chunks = kept;
        skimmed = left_out;
        if skimmed {
            log::info!("study intake: reading {} of {before} sections for the question", all_chunks.len());
        }
    }

    let truncated = all_chunks.len() > MAX_CHUNKS;
    if truncated {
        all_chunks.truncate(MAX_CHUNKS);
    }
    let total = all_chunks.len() as u32;
    if total == 0 {
        return Err("No readable text found in the uploaded files.".to_string());
    }
    let source_names: Vec<String> = sources.iter().map(|s| s.name.clone()).collect();
    // How much real study material we kept — sets how many flashcards and
    // questions to ask for (see workspace_targets). Measured on the deduped chunks
    // so duplicate slides/pages don't inflate the target.
    let source_alnum: usize = all_chunks
        .iter()
        .map(|(_, _, c)| c.chars().filter(|ch| ch.is_alphanumeric()).count())
        .sum();

    // Fast path (big-context / powerful-PC tier): if the whole deduped corpus
    // fits one context window, write the guide in a single pass — faster and
    // higher quality than map-reduce, since nothing is lost across chunk
    // boundaries. Small-context laptop models fall through to map-reduce.
    let combined: String = all_chunks
        .iter()
        .map(|(_, _, c)| c.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    if !truncated
        && combined.chars().count()
            <= chunk_char_budget(
                context_size,
                if goal == DigestGoal::AnswerTask { answer_output_tokens(task, context_size) } else { REDUCE_OUTPUT_TOKENS },
            )
    {
        if goal == DigestGoal::AnswerTask {
            // The whole document fits: answer from the document itself, in one
            // pass, with nothing lost to note-taking.
            progress(IngestProgress {
                stage: "reducing".to_string(),
                current: 0,
                total: 1,
                detail: "Writing your answer".to_string(),
            });
            let prompt = build_answer_prompt(model_path, &source_names, &combined, task, false);
            let answer = clean_notes(&generate(&prompt, answer_output_tokens(task, context_size))?);
            if answer_is_unusable(&answer) {
                return Err(unreadable_document_error(&source_names));
            }
            progress(IngestProgress {
                stage: "done".to_string(),
                current: total,
                total,
                detail: "Done".to_string(),
            });
            return Ok(StudyDigest {
                guide_markdown: with_flashcards_card(answer, extras),
                source_names,
                chunk_count: total,
            });
        }
        progress(IngestProgress {
            stage: "reducing".to_string(),
            current: 0,
            total: 1,
            detail: "Building study guide".to_string(),
        });
        let targets = guide_targets(source_alnum);
        let prompt = build_single_pass_prompt(model_path, &source_names, &combined, &targets);
        let guide = clean_notes(&generate(&prompt, targets.max_tokens)?);
        if guide_is_unusable(&guide) {
            log::info!(
                "study intake: single-pass guide unusable ({} alnum chars)",
                guide.trim().chars().filter(|c| c.is_alphanumeric()).count()
            );
            return Err(unusable_guide_error(&source_names));
        }
        let guide_markdown = finish_guide(model_path, guide, source_alnum, extras, &generate);
        progress(IngestProgress {
            stage: "done".to_string(),
            current: total,
            total,
            detail: "Done".to_string(),
        });
        return Ok(StudyDigest {
            guide_markdown,
            source_names,
            chunk_count: total,
        });
    }

    // MAP: per-chunk study notes. A failed chunk is skipped, not fatal.
    let mut notes: Vec<String> = Vec::new();
    for (i, (name, idx, chunk)) in all_chunks.iter().enumerate() {
        progress(IngestProgress {
            stage: "mapping".to_string(),
            current: i as u32,
            total,
            detail: name.clone(),
        });
        let prompt = build_map_prompt(model_path, name, *idx, chunk);
        match generate(&prompt, map_tokens) {
            Ok(out) => {
                let clean = clean_notes(&out);
                if !note_is_empty_or_refusal(&clean) {
                    notes.push(format!("### {name} (part {})\n{clean}", idx + 1));
                }
            }
            Err(e) => log::warn!("study intake: skipped {name} part {} ({e})", idx + 1),
        }
    }
    log::info!(
        "study intake: {}/{total} chunk(s) yielded notes",
        notes.len()
    );
    if notes.is_empty() {
        return Err(unusable_guide_error(&source_names));
    }

    let reduce_budget = chunk_char_budget(context_size, REDUCE_OUTPUT_TOKENS);

    // Not a study request: the reading above was the part the size demanded.
    // Answer what was asked from those notes and stop — no guide, no extras.
    if goal == DigestGoal::AnswerTask {
        progress(IngestProgress {
            stage: "reducing".to_string(),
            current: 0,
            total: 1,
            detail: "Writing your answer".to_string(),
        });
        let mut answer = answer_from_notes(
            &notes,
            &source_names,
            model_path,
            task,
            reduce_budget,
            &generate,
            0,
        )?;
        if answer_is_unusable(&answer) {
            return Err(unreadable_document_error(&source_names));
        }
        if truncated {
            answer.push_str(&format!(
                "\n\n> Note: this material was long, so I read the first {MAX_CHUNKS} \
                 sections. Ask about a specific part to go further."
            ));
        }
        if skimmed {
            answer.push_str(skimmed_note(task));
        }
        progress(IngestProgress {
            stage: "done".to_string(),
            current: total,
            total,
            detail: "Done".to_string(),
        });
        return Ok(StudyDigest {
            guide_markdown: with_flashcards_card(answer, extras),
            source_names,
            chunk_count: total,
        });
    }

    // REDUCE: fold notes into a single guide.
    progress(IngestProgress {
        stage: "reducing".to_string(),
        current: 0,
        total: 1,
        detail: "Building study guide".to_string(),
    });
    // Its cut last line goes in finish_guide: cutting here too dropped a whole
    // last line ("- ATP – energy molecule") after the cut one.
    let mut guide = reduce_notes(&notes, &source_names, model_path, reduce_budget, &generate, 0)?;

    if guide_is_unusable(&guide) {
        return Err(unusable_guide_error(&source_names));
    }

    if truncated {
        guide.push_str(&format!(
            "\n\n> Note: this material was large, so the guide covers the first {MAX_CHUNKS} \
             sections. Ask about a specific topic to go deeper."
        ));
    }

    let guide_markdown = finish_guide(model_path, guide, source_alnum, extras, &generate);

    progress(IngestProgress {
        stage: "done".to_string(),
        current: total,
        total,
        detail: "Done".to_string(),
    });

    Ok(StudyDigest {
        guide_markdown,
        source_names,
        chunk_count: total,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_documents_titles_are_listed() {
        let lease = "CONTRATO DE ARRENDAMIENTO DE VIVIENDA\nEn Alicante, a 28 de agosto de 2026.\nCLÁUSULAS\n1. OBJETO. La arrendadora alquila la vivienda.\n6. ANIMALES DE COMPAÑÍA. Se permiten animales pequeños, máximo dos.\n10. VISITAS Y HUÉSPEDES. Los invitados pueden quedarse diez noches.\nANEXO I. INVENTARIO (revisado el 28 de agosto de 2026)\nUna mancha pequeña en la alfombra.";
        let chunks = vec![("contrato.txt".to_string(), 0, lease.to_string())];
        let titles = super::section_titles(&chunks, 600).unwrap();
        assert!(titles.contains("6. ANIMALES DE COMPAÑÍA"), "{titles}");
        assert!(titles.contains("10. VISITAS Y HUÉSPEDES"), "{titles}");
        assert!(titles.contains("ANEXO I"), "{titles}");
        assert!(!titles.contains("Se permiten"), "titles only: {titles}");
        assert!(!titles.contains("mancha"), "{titles}");
        // Plain prose has no titles.
        let prose = vec![("notes.txt".to_string(), 0, "Photosynthesis happens in the chloroplasts.\nThe light reactions make ATP.".to_string())];
        assert!(super::section_titles(&prose, 600).is_none());
    }

    #[test]
    fn whole_files_are_read_spread_and_chats_from_their_newest_part() {
        let mut long = String::from("Tema 1: La célula\n");
        for i in 0..400 {
            long.push_str(&format!("Párrafo {i} con bastante texto sobre la materia para que cuente como un párrafo largo de verdad.\n"));
            if i % 100 == 99 {
                long.push_str(&format!("Tema {}: Otro tema\n", i / 100 + 2));
            }
        }
        let chunks = vec![("apuntes.pdf".to_string(), 0u32, long)];
        let spread = super::spread_passages(&chunks, 4_000).unwrap();
        assert!(spread.chars().count() <= 4_400, "{}", spread.chars().count());
        assert!(spread.contains("Tema 1") && spread.contains("Tema 5"), "every heading");
        assert!(spread.contains("Párrafo 0 ") && spread.contains("Párrafo 3"), "the start");
        assert!((300..400).any(|i| spread.contains(&format!("Párrafo {i} "))), "the end too, not only the start");
        assert!(spread.contains("[…]"));
        let mut chat = String::new();
        for d in 1..=20 {
            chat.push_str(&format!("{d:02}/11/26, 10:00 - Laura: mensaje del dia {d} sin nada\n"));
        }
        chat.push_str("21/11/26, 18:00 - Profe Marta: para el lunes ejercicios 4 y 5 de la pagina 80\n");
        let chats = vec![("Chat de WhatsApp con 4ºB.txt".to_string(), 0u32, chat)];
        let read = super::select_passages(&chats, "q deberes hay pa mañana", 300).unwrap();
        assert!(read.contains("ejercicios 4 y 5"), "{read}");
        assert!(super::asks_about_lately("what's the homework for tomorrow"));
        assert!(!super::asks_about_lately("explain photosynthesis"));
        assert!(super::newest_part(&chunks, 500).is_none(), "notes are not a chat");
        assert_eq!(super::date_of("Fecha: lun, 3 mar 2025 10:00"), Some((2025, 3, 3)));
        assert_eq!(super::date_of("Reunión del 4 de abril de 2024"), Some((2024, 4, 4)));
        assert_eq!(super::date_of("[05/06/23, 09:12] Pau: hola"), Some((2023, 6, 5)));
        assert_eq!(super::date_of("2022-01-30 backup done"), Some((2022, 1, 30)));
        assert_eq!(super::date_of("March 7, 2021"), Some((2021, 3, 7)));
        assert_eq!(super::date_of("se marcho a las 5"), None);
        // A mail dump, newest first: the newest part is its start.
        let mut dump = String::new();
        for d in (1..=9).rev() {
            dump.push_str(&format!("Fecha: {d} may 2025\nAsunto: aviso {d}\nTexto del aviso numero {d}.\n\n"));
        }
        let mails = vec![("Correos.txt".to_string(), 0u32, dump)];
        let newest = super::newest_part(&mails, 60).unwrap();
        assert!(newest.contains("aviso 9") && !newest.contains("aviso 1"), "{newest}");
    }

    /// A question naming one student reads only that student's report.
    #[test]
    fn a_name_in_one_file_reads_only_that_file() {
        let chunks = vec![
            ("informe_1.pdf".to_string(), 0, "Alumna: Lucia Gomez. Comentario de la tutora: participa mucho y entrega todo a tiempo.".to_string()),
            ("informe_2.pdf".to_string(), 0, "Alumno: Pablo Ruiz. Comentario de la tutora: debe mejorar la puntualidad.".to_string()),
        ];
        let passages = super::select_passages(&chunks, "que dice la tutora de Pablo en el comentario", 4_000).expect("passages");
        assert!(passages.contains("puntualidad") && !passages.contains("participa"), "{passages}");
        assert!(super::only_the_file_naming(&chunks, "que dice la tutora en el comentario").is_none());
    }

    /// Passages from two files say which file each came from; one file stays unlabelled.
    #[test]
    fn passages_say_which_file_they_came_from() {
        let chunks = vec![
            ("informe_lucia.pdf".to_string(), 0, "Lucia Gomez, 2 ESO. Comentario de la tutora: Lucia participa mucho en clase y entrega todo a tiempo.\nOtra linea sin interes que habla de horarios del centro y del comedor escolar.".to_string()),
            ("informe_pablo.pdf".to_string(), 0, "Pablo Ruiz, 2 ESO. Comentario de la tutora: Pablo debe mejorar la puntualidad y estudiar mas matematicas.".to_string()),
        ];
        let passages = super::select_passages(&chunks, "que dice la tutora en el comentario de puntualidad y participa", 4_000).expect("passages");
        assert!(passages.contains("[from informe_lucia.pdf]") && passages.contains("[from informe_pablo.pdf]"), "{passages}");
        assert!(passages.find("[from informe_lucia.pdf]") < passages.find("participa mucho"), "{passages}");
        let one = super::select_passages(&chunks[..1], "comentario de la tutora participa", 4_000).expect("passages");
        assert!(!one.contains("[from "), "{one}");
    }

    /// The passages a question about a long file is answered from, as the app picks them (run by hand).
    #[test]
    #[ignore]
    fn passages_probe() {
        let (Ok(doc), Ok(task)) = (std::env::var("GC_DOC"), std::env::var("GC_TASK")) else { return };
        let text = std::fs::read_to_string(doc).unwrap();
        let chunks: Vec<(String, u32, String)> = chunk_document(&text, chunk_char_budget(8192, MAP_OUTPUT_TOKENS)).into_iter().enumerate().map(|(i, c)| ("doc".to_string(), i as u32, c)).collect();
        let before = chunks.len();
        let (chunks, removed) = dedup_and_prefilter(chunks);
        let budget = chunk_char_budget_at(8192, answer_output_tokens(&task, 8192), 3.5);
        println!("chunks {before}, removed {removed}, budget {budget}");
        println!("{}", select_passages(&chunks, &task, budget).unwrap_or_default());
    }

    use super::*;

    /// "what is this" about a long log reads its start and end, not all seven
    /// sections; a specific question reads the sections that mention it; and
    /// "read all of it" reads everything.
    #[test]
    fn a_question_about_a_long_document_reads_only_what_answers_it() {
        let chunks: Vec<(String, u32, String)> = (0..7)
            .map(|i| ("log".to_string(), i, format!("section {i} ordinary lines")))
            .collect();
        let (kept, skimmed) = select_chunks_for_task(chunks.clone(), "what is this", 2);
        assert!(skimmed);
        assert_eq!(kept.iter().map(|c| c.1).collect::<Vec<_>>(), vec![0, 6]);

        let mut with_panic = chunks.clone();
        with_panic[4].2 = "PANIC at runner.rs cannot move state".to_string();
        let (kept, _) = select_chunks_for_task(with_panic, "why does it panic", 2);
        assert!(kept.iter().any(|c| c.1 == 4), "the section that mentions it");

        let (kept, skimmed) = select_chunks_for_task(chunks.clone(), "read all of it and summarise", 2);
        assert!(!skimmed);
        assert_eq!(kept.len(), 7);

        let (kept, skimmed) = select_chunks_for_task(chunks[..2].to_vec(), "what is this", 2);
        assert!(!skimmed);
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn a_folding_pass_writes_half_of_what_it_reads() {
        assert_eq!(fold_output_tokens(&"a".repeat(4_900)), 700);
        assert_eq!(fold_output_tokens(&"a".repeat(1_000)), 300);
        assert_eq!(fold_output_tokens(&"a".repeat(40_000)), REDUCE_OUTPUT_TOKENS);
        // Seven notes of a long document on a 4,096 window: every pass but the last
        // asks for less than the guide, and the rounds end.
        let notes: Vec<String> = (0..7).map(|i| format!("### part {i}\n{}", "fact ".repeat(340))).collect();
        let caps = std::cell::RefCell::new(Vec::new());
        let generate = |_: &str, max_tokens: u32| -> Result<String, String> {
            caps.borrow_mut().push(max_tokens);
            Ok("note ".repeat((max_tokens as usize * 35 / 10) / 5))
        };
        reduce_notes(&notes, &["doc".to_string()], "gemma-4-E2B.gguf", 5_000, &generate, 0).unwrap();
        let caps = caps.into_inner();
        assert!(caps.len() <= 7, "{caps:?}");
        assert_eq!(*caps.last().unwrap(), REDUCE_OUTPUT_TOKENS);
        assert!(caps[..caps.len() - 1].iter().all(|cap| *cap < REDUCE_OUTPUT_TOKENS), "{caps:?}");
    }

    #[test]
    fn chunk_char_budget_scales_with_context_and_has_a_floor() {
        assert!(
            chunk_char_budget(4096, MAP_OUTPUT_TOKENS) > chunk_char_budget(2048, MAP_OUTPUT_TOKENS)
        );
        // Tiny/over-reserved contexts still yield the floor, never zero.
        assert!(chunk_char_budget(256, 1024) >= 256 * 2);
    }

    #[test]
    fn a_specific_question_reads_the_paragraphs_with_its_rare_words() {
        let mut text = String::new();
        for n in 0..40 {
            text.push_str(&format!("La república aprobó la reforma número {n} en las Cortes de Madrid.\n"));
        }
        text.push_str("El 14 de abril Francesc Macià proclamó la República Catalana en Barcelona.\n");
        let chunks = vec![("a.txt".to_string(), 0, text)];
        let picked = select_passages(&chunks, "¿Quién proclamó la República Catalana en Barcelona?", 300).unwrap();
        assert!(picked.starts_with("El 14 de abril Francesc Macià"), "{picked}");
        // Words found nowhere point nowhere: the older path takes over.
        assert!(select_passages(&chunks, "photosynthesis chlorophyll", 300).is_none());
    }

    #[test]
    fn an_answer_has_room_for_every_item_asked_for() {
        assert_eq!(answer_output_tokens("hazme 20 preguntas tipo test de este tema", 16_384), 2_520);
        assert_eq!(answer_output_tokens("hazme 20 preguntas tipo test de este tema", 2_048), REDUCE_OUTPUT_TOKENS);
        assert_eq!(answer_output_tokens("¿qué dice el artículo 14?", 16_384), REDUCE_OUTPUT_TOKENS);
    }

    #[test]
    fn a_passage_brings_the_heading_above_it() {
        let text = "Artículo 46\n\nLos poderes públicos garantizarán la conservación del patrimonio histórico, cultural y artístico.\n\n\
                    Subir\n\nArtículo 47\n\nTodos los españoles tienen derecho a disfrutar de una vivienda digna y adecuada.\n\n\
                    Artículo 48\n\nLos poderes públicos promoverán las condiciones para la participación de la juventud.";
        let chunks = vec![("ce.pdf".to_string(), 0u32, text.to_string())];
        let picked = select_passages(&chunks, "¿qué artículo habla del derecho a una vivienda digna?", 400).unwrap();
        assert!(picked.contains("Artículo 47") && picked.contains("vivienda digna"), "{picked}");
        assert!(!picked.contains("Subir"));
        // A PDF breaks paragraphs into short lines: the heading can be further up.
        let pdf = "Artículo 28\n\n1. Todos tienen derecho a sindicarse libremente. La ley podrá limitar o\nexceptuar el ejercicio de este derecho a las Fuerzas o Institutos armados\no a los demás Cuerpos sometidos a disciplina militar y regulará las\npeculiaridades de su ejercicio para los funcionarios públicos.\n2. Se reconoce el derecho a la huelga de los trabajadores para la defensa de sus intereses.";
        let chunks = vec![("ce.pdf".to_string(), 0u32, pdf.to_string())];
        let picked = select_passages(&chunks, "¿qué artículo reconoce el derecho a la huelga?", 400).unwrap();
        assert!(picked.contains("Artículo 28") && picked.contains("huelga"), "{picked}");
        assert!(asks_for_an_overview("Summarise this in 5 bullet points"));
        assert!(asks_for_an_overview("¿De qué trata?"));
        assert!(!asks_for_an_overview("What are cristae and what do they do?"));
    }

    #[test]
    fn pieces_are_cut_by_the_engines_own_count() {
        let prose = vec![StudySource { name: "a.txt".into(), text: "word ".repeat(2_000) }];
        // Four characters a token, less a tenth: 3.6.
        let measured = chars_per_token(&prose, |text| text.chars().count() / 4);
        assert!((measured - 3.6).abs() < 0.01, "{measured}");
        assert!(chunk_char_budget_at(4096, MAP_OUTPUT_TOKENS, measured) > chunk_char_budget(4096, MAP_OUTPUT_TOKENS));
        // Dense material, or no count at all, falls back to the old guess.
        assert_eq!(chars_per_token(&prose, |text| text.chars().count()), 2.0);
        assert_eq!(chars_per_token(&prose, |_| 0), 2.0);
    }

    #[test]
    fn chunk_document_packs_paragraphs_within_budget() {
        let text = "alpha paragraph.\n\nbeta paragraph.\n\ngamma paragraph.";
        let chunks = chunk_document(text, 20);
        assert!(!chunks.is_empty());
        for c in &chunks {
            assert!(c.chars().count() <= 20, "chunk over budget: {c:?}");
        }
        // No content lost.
        let joined: String = chunks.join(" ");
        for word in ["alpha", "beta", "gamma"] {
            assert!(joined.contains(word), "lost {word}");
        }
    }

    #[test]
    fn chunk_document_hard_splits_an_oversized_paragraph() {
        let big = "x".repeat(1000);
        let chunks = chunk_document(&big, 100);
        assert!(chunks.len() >= 10);
        for c in &chunks {
            assert!(c.chars().count() <= 100);
        }
    }

    #[test]
    fn clean_notes_strips_think_blocks_and_markers() {
        let raw = "<think>reasoning here</think>- a fact<|im_end|>";
        assert_eq!(clean_notes(raw), "- a fact");
    }

    #[test]
    fn a_self_introduction_goes_and_a_spanish_guide_gets_spanish_section_names() {
        let raw = "Como GreenCube, un modelo de lenguaje grande desarrollado por Google DeepMind, he preparado la guía.\n\n\
                   # Guía de Estudio: Constitución\n\n## 1. Overview\nEste título establece los derechos de la persona y las libertades.\n\n\
                   ## 2. Key Concepts\n* **Igualdad (Art. 14):** todos los españoles son iguales ante la ley.\n\n## 4. Practice Questions\n1. ¿Qué dice el artículo 14?";
        let guide = clean_notes(raw);
        assert!(guide.starts_with("# Guía de Estudio"), "{guide}");
        assert!(guide.contains("## 1. Resumen") && guide.contains("## 2. Conceptos clave") && guide.contains("## 4. Preguntas de repaso"));
        // An English guide, and a first paragraph that is the content, stay as they are.
        let english = "Photosynthesis turns light into sugar in the chloroplasts of the leaf.\n\n## 1. Overview\nPlants make food.";
        assert_eq!(clean_notes(english), english);
    }

    #[test]
    fn is_low_content_flags_furniture_but_keeps_real_text() {
        assert!(is_low_content("12  34  56  78  90  9")); // bare page-number row
        assert!(is_low_content("   ")); // empty-ish
        assert!(!is_low_content(
            "Mitochondria are the powerhouse of the cell; they generate ATP \
             through oxidative phosphorylation across the inner membrane."
        ));
        // STEM safety: formula/data-heavy chunks (mostly symbols/digits) must
        // be KEPT — they're exactly what a student is revising.
        assert!(!is_low_content(
            "Newton's second law: F = ma. Kinetic energy KE = 1/2 m v^2. \
             Momentum p = m v. Gravitational constant G = 6.674e-11."
        ));
        assert!(!is_low_content(
            "Ideal gas law PV = nRT relates pressure, volume, moles, and \
             temperature with R = 8.314 J/(mol K)."
        ));
    }

    #[test]
    fn dedup_and_prefilter_collapses_duplicates_and_drops_furniture() {
        let body = "Photosynthesis converts light energy into chemical energy stored within \
                    glucose molecules, releasing oxygen as a byproduct during the light dependent \
                    reactions that occur inside the thylakoid membranes of plant chloroplasts \
                    where chlorophyll pigments absorb incoming photons from sunlight.";
        let chunks = vec![
            ("textbook.pdf".to_string(), 0, body.to_string()),
            ("slides.pdf".to_string(), 0, body.to_string()), // exact copy → dropped
            ("toc.pdf".to_string(), 0, "1 2 3 4 5 6 7 8 9".to_string()), // furniture → dropped
            (
                "lecture.pdf".to_string(),
                0,
                "Cellular respiration breaks down glucose molecules to release stored ATP energy, \
                 consuming oxygen and producing carbon dioxide and water through glycolysis, the \
                 citric acid cycle, and the electron transport chain located within mitochondria."
                    .to_string(),
            ),
        ];
        let (kept, removed) = dedup_and_prefilter(chunks);
        assert_eq!(removed, 2, "should drop the duplicate and the furniture");
        assert_eq!(kept.len(), 2);
        // The two distinct topics survive.
        assert!(kept.iter().any(|(n, _, _)| n == "textbook.pdf"));
        assert!(kept.iter().any(|(n, _, _)| n == "lecture.pdf"));
    }

    /// Manual: does the force-close-think trick actually suppress LFM2.5's
    /// reasoning (vs being ignored like /no_think)? Loads LFM2.5 (~5GB).
    ///   cargo test --release --lib study_intake::manual::lfm_force_close_think -- --ignored --nocapture
    #[test]
    #[ignore = "manual: needs LFM2.5 GGUF in C:\\models, loads ~5GB"]
    fn manual_lfm_force_close_think() {
        let path = "C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf";
        let loaded = crate::runtime::load_model(path).expect("load LFM2.5");
        let material = "Photosynthesis converts light energy into chemical energy stored in \
            glucose. It happens in chloroplasts. The light reactions produce ATP and NADPH; \
            the Calvin cycle fixes carbon dioxide into sugar using that ATP and NADPH.";
        let alnum = material.chars().filter(|c| c.is_alphanumeric()).count();
        let prompt = build_single_pass_prompt(
            path,
            &["notes.docx".to_string()],
            material,
            &guide_targets(alnum),
        );
        assert!(
            prompt.contains("<think>\n\n</think>\n\n"),
            "single-pass prompt must force-close the think block"
        );
        let started = std::time::Instant::now();
        let out = crate::inference::generate_with(
            &loaded.backend,
            &loaded.model,
            &prompt,
            REDUCE_OUTPUT_TOKENS,
            8192,
        )
        .expect("generate");
        let ms = started.elapsed().as_millis();
        let reopened_think = out.contains("<think>");
        let gen_tokens = loaded
            .model
            .str_to_token(&out, crate::llm_text::AddBos::Never)
            .map(|t| t.len())
            .unwrap_or(0);
        println!(
            "LFM FORCE-CLOSE TEST: reopened_think={reopened_think} | gen_tokens={gen_tokens} | {ms} ms | hit_cap={}",
            gen_tokens as u32 >= REDUCE_OUTPUT_TOKENS
        );
        println!(
            "---- output head ----\n{}\n----",
            out.chars().take(700).collect::<String>()
        );
    }

    /// Manual: full single-pass study pipeline on LFM2.5, printing the per-pass
    /// timing lines + the produced guide. Mirrors a tiny-doc study run.
    #[test]
    #[ignore = "manual: needs LFM2.5 GGUF in C:\\models, loads ~5GB"]
    fn manual_lfm_study_end_to_end() {
        let path = "C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf";
        let loaded = crate::runtime::load_model(path).expect("load LFM2.5");
        let model = &loaded.model;
        let backend = loaded.backend;
        let source = StudySource {
            name: "Cell Biology Study Notes.docx".to_string(),
            text: "Cell Biology Study Notes. Cells are the basic unit of life. Mitochondria \
                produce ATP through cellular respiration. The nucleus stores DNA and controls \
                the cell. Ribosomes synthesize proteins. The cell membrane regulates what \
                enters and exits. Chloroplasts carry out photosynthesis, converting light \
                into glucose. Cell division occurs by mitosis."
                .to_string(),
        };
        let generate = |prompt: &str, max_tokens: u32| -> Result<String, String> {
            use crate::llm_text::AddBos;
            let pt = model
                .str_to_token(prompt, AddBos::Always)
                .map(|t| t.len())
                .unwrap_or(0);
            let t0 = std::time::Instant::now();
            let out = crate::inference::generate_with(backend, model, prompt, max_tokens, 8192)
                .map_err(|e| e.to_string())?;
            let ms = t0.elapsed().as_millis();
            let gt = model
                .str_to_token(&out, AddBos::Never)
                .map(|t| t.len())
                .unwrap_or(0);
            println!(
                "Study pass timing: prompt {pt} tok | gen {gt} tok ({:.1} tok/s) | {ms} ms | cap {max_tokens} | hit_cap={}",
                if ms > 0 { gt as f64 * 1000.0 / ms as f64 } else { 0.0 },
                gt as u32 >= max_tokens
            );
            Ok(out)
        };
        let digest = build_digest(&[source], "", DigestGoal::StudyGuide, path, 8192, generate, |_p| {}).expect("digest");
        println!(
            "==== GUIDE ({} source(s), {} chunk(s)) ====\n{}\n====",
            digest.source_names.len(),
            digest.chunk_count,
            digest.guide_markdown
        );
    }

    /// Manual: a genuinely large/messy multi-topic cram dump. Confirms the
    /// size-scaling still yields the FULLER artifact (more cards/questions) — i.e.
    /// we shrank tiny docs without capping big ones — and prints the timing lines.
    ///   cargo test --release --lib study_intake::tests::manual_lfm_study_large_doc -- --ignored --nocapture
    #[test]
    #[ignore = "manual: needs LFM2.5 GGUF in C:\\models, loads ~5GB"]
    fn manual_lfm_study_large_doc() {
        let path = "C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf";
        let loaded = crate::runtime::load_model(path).expect("load LFM2.5");
        let model = &loaded.model;
        let backend = loaded.backend;
        // A genuinely large/messy, mixed-subject cram dump: inconsistent casing,
        // run-on bullets, many distinct topics. Sized so source_alnum lands in the
        // upper tier — clearly FULLER than the tiny-doc floor, while staying one
        // single-pass window and under the token cap so the JSON completes.
        let messy = "EXAM CRAM — mixed notes (DO NOT lose these!!)\n\n\
            BIOLOGY: cell = basic unit of life. mitochondria make ATP (cellular respiration: \
            glycolysis -> Krebs/citric acid cycle -> electron transport chain). nucleus holds DNA, \
            runs the cell, contains nucleolus (makes ribosomes). ribosomes => protein synthesis \
            (translation of mRNA). cell membrane = selective barrier, controls what gets in/out \
            (osmosis = water, diffusion = high to low conc, active transport uses ATP against the \
            gradient). chloroplasts: photosynthesis, light reactions + Calvin cycle, light + CO2 + \
            H2O -> glucose + O2. mitosis = 1 cell into 2 identical diploid; meiosis = gametes, \
            halves chromosomes (haploid), genetic variation via crossing over + independent \
            assortment. enzymes = biological catalysts, lower activation energy, denature at high \
            temp / wrong pH. DNA = double helix, base pairs A-T and G-C, replication semi-conservative.\n\n\
            CHEMISTRY notes:: atom = protons(+)/neutrons(0) in nucleus, electrons(-) in shells/orbitals. \
            atomic number = protons; mass number = protons + neutrons; isotopes differ in neutrons. \
            ionic bond = transfer of electrons (metal + nonmetal) -> giant lattice; covalent = sharing \
            (simple molecular or giant covalent like diamond); metallic = sea of delocalised electrons. \
            moles: n = mass/Mr; concentration = mol/dm3. ideal gas PV=nRT, R=8.314. acids donate H+, \
            pH = -log[H+], pH<7 acidic, >7 alkaline; strong acids fully dissociate. exothermic releases \
            heat (deltaH negative), endothermic absorbs (positive). rate of reaction up with temp, \
            concentration, surface area, catalyst. oxidation = loss of electrons, reduction = gain (OIL RIG).\n\n\
            PHYSICS — forces & energy. Newton 1: object stays at rest/constant velocity unless net \
            force acts. Newton 2: F=ma. Newton 3: every action has an equal & opposite reaction. \
            KE = 1/2 m v^2, GPE = mgh, elastic PE in springs (Hooke's law F=kx). work = force x distance, \
            measured in joules. power = work/time (watts). momentum p = mv, conserved in collisions. \
            waves: v = f x lambda; transverse vs longitudinal; speed of light c = 3e8 m/s. electricity: \
            V = IR (Ohm), power P = VI, series vs parallel circuits. acceleration a = (v-u)/t; \
            equations of motion (suvat). gravity g = 9.8 m/s2 near Earth's surface.\n\n\
            HISTORY (WWII bits): started 1939 (Germany invades Poland), ended 1945. D-Day = June 6 \
            1944, Allied landings at Normandy. Pearl Harbor Dec 7 1941 brought the USA into the war. \
            key causes: Treaty of Versailles resentment, the Great Depression, rise of fascism and \
            Hitler/Nazi Germany, expansionism (appeasement at Munich 1938 failed), failure of the \
            League of Nations. Eastern front: Operation Barbarossa 1941, Stalingrad turning point \
            1942-43. Holocaust = systematic genocide of ~6 million Jews. war ended in Europe May 1945 \
            (VE Day), Pacific after atomic bombs on Hiroshima + Nagasaki Aug 1945 (VJ Day).\n\n\
            random formula box: quadratic x = (-b +/- sqrt(b^2 - 4ac)) / 2a. area of circle = pi r^2, \
            circumference = 2 pi r. Pythagoras a^2 + b^2 = c^2. derivative of x^n is n x^(n-1); \
            integral of x^n is x^(n+1)/(n+1). sin/cos/tan = opp/hyp, adj/hyp, opp/adj (SOHCAHTOA).\n\n\
            GEOGRAPHY: tectonic plates float on the mantle; boundaries = constructive (diverging, \
            new crust), destructive (subduction, volcanoes + earthquakes), conservative (sliding, \
            e.g. San Andreas). the water cycle: evaporation -> condensation -> precipitation -> \
            runoff/infiltration -> back to the sea. rivers erode (hydraulic action, abrasion), \
            transport, and deposit; upper course = waterfalls + V-shaped valleys, lower course = \
            meanders + floodplains. climate vs weather: weather is short-term, climate is the \
            long-term average. greenhouse effect: CO2 + methane trap outgoing infrared, driving \
            global warming; consequences = sea-level rise, extreme weather, habitat loss.\n\n\
            ECONOMICS basics: supply and demand set the market price; demand curve slopes down, \
            supply slopes up, equilibrium where they cross. inflation = sustained rise in the \
            general price level (measured by CPI); deflation is the opposite. GDP = total value of \
            goods + services produced in a year. opportunity cost = the next best alternative \
            given up. fiscal policy = government spending + taxation; monetary policy = central \
            bank setting interest rates + money supply. a recession = two consecutive quarters of \
            negative GDP growth.\n\n\
            ENGLISH LIT terms: metaphor = direct comparison (no like/as); simile uses like/as; \
            personification gives human traits to non-human things. alliteration = repeated initial \
            consonant sounds; onomatopoeia = words that imitate sounds. a sonnet = 14 lines, often \
            iambic pentameter; a soliloquy = a character speaking thoughts aloud, alone on stage. \
            dramatic irony = the audience knows what a character does not. theme = the central idea; \
            tone = the writer's attitude; foreshadowing hints at events to come."
            .to_string();
        // source_alnum reflects the FULL source — that's what drives artifact
        // size. (On this RAM-tight box, generate_with clamps the live context to
        // 2048, so a doc this large would map-reduce; here we exercise the stage
        // Fix 2 actually changed — the workspace pass — directly, feeding it the
        // compressed guide reduce/single-pass would emit, sized to fit 2048.)
        let source_alnum = messy.chars().filter(|c| c.is_alphanumeric()).count();
        let guide = "## Overview\nA multi-subject revision sheet covering biology, chemistry, \
            physics, history and geography.\n\n\
            ## Key Concepts\n\
            - Biology: the cell is the basic unit of life; mitochondria make ATP via respiration; \
            the nucleus stores DNA; ribosomes build proteins; chloroplasts run photosynthesis; \
            mitosis makes two identical cells.\n\
            - Chemistry: atoms have protons, neutrons and electrons; ionic bonds transfer electrons \
            while covalent bonds share them; the ideal gas law is PV=nRT; acids donate H+ and \
            pH = -log[H+].\n\
            - Physics: Newton's laws (F=ma; every action has an equal and opposite reaction); \
            kinetic energy = 1/2 m v^2; momentum p=mv is conserved in collisions; for waves \
            v = f x lambda.\n\
            - History: WWII ran 1939-1945; causes included the Treaty of Versailles, the Great \
            Depression and the rise of fascism; D-Day was 6 June 1944.\n\
            - Geography: tectonic plate boundaries cause earthquakes and volcanoes; the water cycle \
            moves water by evaporation, condensation and precipitation; the greenhouse effect \
            drives global warming.\n\n\
            ## Key Terms\n\
            - `ATP` — the cell's energy currency, produced by mitochondria.\n\
            - `covalent bond` — a chemical bond formed by sharing electrons.\n\
            - `momentum` — mass times velocity, conserved in collisions.";
        let t = workspace_targets(source_alnum);
        println!(
            "LARGE-DOC targets: source_alnum={source_alnum} -> plan={} cards={} questions={} cap={}",
            t.plan, t.cards, t.questions, t.max_tokens
        );
        let generate = |prompt: &str, max_tokens: u32| -> Result<String, String> {
            use crate::llm_text::AddBos;
            let pt = model
                .str_to_token(prompt, AddBos::Always)
                .map(|t| t.len())
                .unwrap_or(0);
            let t0 = std::time::Instant::now();
            // 2048 = the live context this box actually allocates (RAM-clamped).
            let out = crate::inference::generate_with(backend, model, prompt, max_tokens, 2048)
                .map_err(|e| e.to_string())?;
            let ms = t0.elapsed().as_millis();
            let gt = model
                .str_to_token(&out, AddBos::Never)
                .map(|t| t.len())
                .unwrap_or(0);
            println!(
                "Study pass timing: prompt {pt} tok | gen {gt} tok ({:.1} tok/s) | {ms} ms | cap {max_tokens} | hit_cap={}",
                if ms > 0 { gt as f64 * 1000.0 / ms as f64 } else { 0.0 },
                gt as u32 >= max_tokens
            );
            Ok(out)
        };
        let artifact = try_build_workspace_artifact(path, guide, source_alnum, &generate)
            .expect("large-doc workspace artifact");
        println!("==== ARTIFACT (large doc) ====\n{artifact}\n====");
    }

    /// Manual: drive build_single_pass_prompt directly on a fuller multi-topic doc
    /// to show the GUIDE-GEN pass scales UP (more sections, higher cap, more gen
    /// tokens) vs the 40-word floor — not just shrinks. (On this RAM-clamped box
    /// the live ctx is 2048, so a *full* large doc can't fit one single-pass
    /// window; this mid-tier doc fits and demonstrates real on-model scale-up. The
    /// 12/6/8 ceiling is covered deterministically by the non-model unit tests.)
    ///   cargo test --release --lib study_intake::tests::manual_lfm_guide_scales_up -- --ignored --nocapture
    #[test]
    #[ignore = "manual: needs LFM2.5 GGUF in C:\\models, loads ~5GB"]
    fn manual_lfm_guide_scales_up() {
        let path = "C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf";
        let loaded = crate::runtime::load_model(path).expect("load LFM2.5");
        let model = &loaded.model;
        let backend = loaded.backend;
        // A fuller multi-topic doc — sized so source_alnum lands well above the
        // tiny-doc floor while the prompt + scaled output still fit the live 2048.
        let material = "Photosynthesis converts light energy into chemical energy stored in \
            glucose; it happens in the chloroplasts. The light-dependent reactions produce ATP \
            and NADPH, and the Calvin cycle fixes carbon dioxide into sugar using that ATP and \
            NADPH. Cellular respiration is the reverse idea: mitochondria break glucose down to \
            release ATP, through glycolysis, the citric acid cycle, and the electron transport \
            chain. The nucleus stores the cell's DNA and directs its activities, while ribosomes \
            translate messenger RNA into proteins. The cell membrane is a selective barrier that \
            controls what enters and leaves: small molecules cross by diffusion, water by osmosis, \
            and the cell spends ATP on active transport to move substances against their \
            concentration gradient. Enzymes are biological catalysts that lower activation energy \
            and are sensitive to temperature and pH. Cell division by mitosis produces two \
            genetically identical diploid cells for growth and repair, whereas meiosis halves the \
            chromosome number to make gametes and creates variation through crossing over. \
            DNA is a double helix whose bases pair A with T and G with C; replication is \
            semi-conservative, each strand templating a new partner. Genes are stretches of DNA \
            that code for proteins, and mutations are changes in the base sequence that can be \
            silent, harmful, or beneficial. In genetics, alleles can be dominant or recessive; a \
            Punnett square predicts offspring ratios, and a homozygous organism carries two \
            identical alleles while a heterozygous one carries two different alleles. Ecosystems \
            transfer energy along food chains from producers to consumers to decomposers, and only \
            about ten percent of energy passes to each next trophic level. The carbon cycle moves \
            carbon between the atmosphere, living things, and the oceans through photosynthesis, \
            respiration, decomposition, and combustion. Natural selection drives evolution: \
            individuals with advantageous inherited traits survive and reproduce more, so those \
            traits become more common in a population over many generations."
            .to_string();
        let source_alnum = material.chars().filter(|c| c.is_alphanumeric()).count();
        let targets = guide_targets(source_alnum);
        println!(
            "GUIDE-GEN scale-up targets: source_alnum={source_alnum} -> concepts={} terms={} questions={} cap={}",
            targets.concepts, targets.terms, targets.questions, targets.max_tokens
        );
        let prompt = build_single_pass_prompt(
            path,
            &["biology notes.docx".to_string()],
            &material,
            &targets,
        );
        let generate = |prompt: &str, max_tokens: u32| -> Result<String, String> {
            use crate::llm_text::AddBos;
            let pt = model
                .str_to_token(prompt, AddBos::Always)
                .map(|t| t.len())
                .unwrap_or(0);
            let t0 = std::time::Instant::now();
            // 2048 = the live context this box actually allocates (RAM-clamped).
            let out = crate::inference::generate_with(backend, model, prompt, max_tokens, 2048)
                .map_err(|e| e.to_string())?;
            let ms = t0.elapsed().as_millis();
            let gt = model
                .str_to_token(&out, AddBos::Never)
                .map(|t| t.len())
                .unwrap_or(0);
            println!(
                "Study pass timing: prompt {pt} tok | gen {gt} tok ({:.1} tok/s) | {ms} ms | cap {max_tokens} | hit_cap={}",
                if ms > 0 { gt as f64 * 1000.0 / ms as f64 } else { 0.0 },
                gt as u32 >= max_tokens
            );
            Ok(out)
        };
        let guide = clean_notes(&generate(&prompt, targets.max_tokens).expect("guide"));
        println!("==== GUIDE-GEN MARKDOWN (fuller doc) ====\n{guide}\n====");
    }

    /// Manual: four-model writing bake-off. Runs the SAME messy student-notes doc
    /// through the UNCHANGED study-guide pipeline (build_digest) for the model
    /// named in GREENCUBE_BAKEOFF_MODEL, printing the per-pass timing lines and
    /// the final study-guide output. Run once per model — a separate process
    /// isolates a load crash. NO per-model prompt tuning: identical prompt for all.
    ///   GREENCUBE_BAKEOFF_MODEL=C:/models/Qwen3.5-4B-Q4_K_M.gguf \
    ///     cargo test --release --lib study_intake::tests::manual_study_bakeoff -- --ignored --nocapture
    #[test]
    #[ignore = "manual: model bake-off; set GREENCUBE_BAKEOFF_MODEL"]
    fn manual_study_bakeoff() {
        // One genuinely messy real-student biology notes doc — abbreviations,
        // inconsistent caps, arrows, fragments, a couple of structure cues. The
        // facts are clear enough to grade the quiz answers against.
        let doc = "bio notes - TEST FRI!!! (cells + genetics, don't fail this time)\n\n\
            CELL STUFF:\n\
            - mitochondria = \"powerhouse\", make ATP by aerobic respiration. loads of them in muscle cells\n\
            - nucleus -> stores the DNA, controls the cell. has a nucleolus (makes ribosomes)\n\
            - ribosomes = protein synthesis (read the mRNA)\n\
            - chloroplast ONLY in plant cells, does photosynthesis: light + CO2 + H2O -> glucose + O2\n\
            - cell membrane = partially permeable, controls what goes in/out. diffusion (high->low), \
            osmosis (water), active transport NEEDS atp (goes low->high against gradient)\n\
            - cell wall = plants only, made of cellulose, gives support\n\n\
            resp vs photo (DO NOT MIX UP):\n\
            respiration: glucose + O2 -> CO2 + H2O + energy(ATP). in mitochondria, in ALL cells all the time\n\
            photosynthesis: basically the reverse, in chloroplasts, needs light\n\n\
            DNA / genetics bit:\n\
            - DNA is a double helix, bases pair A-T and C-G\n\
            - a gene = a section of DNA that codes for a protein\n\
            - mitosis -> 2 identical diploid cells (growth + repair). meiosis -> 4 gametes, haploid, gives variation\n\
            - dominant allele shows even with 1 copy, recessive needs 2 copies\n\
            - enzymes are biological catalysts, get denatured by high temp / wrong pH (active site changes shape)\n\
            - Punnett square = predicts offspring ratios. homozygous = 2 same alleles, heterozygous = 2 different\n\n\
            transport + blood (keeps coming up in past papers):\n\
            - diffusion is PASSIVE, no energy needed. active transport uses energy (ATP)\n\
            - red blood cells carry oxygen using haemoglobin, biconcave, NO nucleus\n\
            - white blood cells = immune defence (phagocytosis + antibodies)\n\
            - xylem carries water UP (roots->leaves), phloem carries sugars both ways (translocation)\n\n\
            misc: osmosis = water moving from HIGH water potential to LOW. plants need magnesium (Mg) to make chlorophyll. \
            aerobic respiration releases MORE energy than anaerobic. anaerobic in humans -> lactic acid."
            .to_string();
        let path = std::env::var("GREENCUBE_BAKEOFF_MODEL")
            .expect("set GREENCUBE_BAKEOFF_MODEL to the GGUF path");
        let alnum = doc.chars().filter(|c| c.is_alphanumeric()).count();
        println!("BAKEOFF MODEL: {path}");
        println!("BAKEOFF DOC: {} chars | source_alnum~{alnum}", doc.len());
        let loaded = match crate::runtime::load_model(&path) {
            Ok(l) => {
                println!("LOAD: ok");
                l
            }
            Err(e) => {
                println!("LOAD: FAILED -- {e}");
                return;
            }
        };
        let model = &loaded.model;
        let backend = loaded.backend;
        let source = StudySource {
            name: "bio notes.docx".to_string(),
            text: doc,
        };
        let generate = |prompt: &str, max_tokens: u32| -> Result<String, String> {
            use crate::llm_text::AddBos;
            let pt = model
                .str_to_token(prompt, AddBos::Always)
                .map(|t| t.len())
                .unwrap_or(0);
            let t0 = std::time::Instant::now();
            // 2048 = the live context this RAM-tight box actually allocates; using
            // it (not 8192) makes generate_with's guard clamp output to the real
            // window instead of overflowing it. build_digest still gets 8192 so the
            // path decision keeps this doc single-pass.
            let out = crate::inference::generate_with(backend, model, prompt, max_tokens, 2048)
                .map_err(|e| e.to_string())?;
            let ms = t0.elapsed().as_millis();
            let gt = model
                .str_to_token(&out, AddBos::Never)
                .map(|t| t.len())
                .unwrap_or(0);
            println!(
                "Study pass timing: prompt {pt} tok | gen {gt} tok ({:.1} tok/s) | {ms} ms | cap {max_tokens} | hit_cap={}",
                if ms > 0 { gt as f64 * 1000.0 / ms as f64 } else { 0.0 },
                gt as u32 >= max_tokens
            );
            Ok(out)
        };
        match build_digest(&[source], "", DigestGoal::StudyGuide, &path, 8192, generate, |_p| {}) {
            Ok(d) => println!(
                "==== BAKEOFF OUTPUT ({} chunk(s)) ====\n{}\n====",
                d.chunk_count, d.guide_markdown
            ),
            Err(e) => println!("PIPELINE ERROR: {e}"),
        }
    }

    #[test]
    fn clean_notes_truncates_unclosed_think_blob() {
        // Complete block: stripped, content after kept.
        assert_eq!(
            clean_notes("<think>reasoning here</think>\n## Overview\nReal guide."),
            "## Overview\nReal guide."
        );
        // UNCLOSED block (model cut off mid-reasoning): everything from <think>
        // on is dropped — a reasoning blob must never masquerade as the guide.
        assert_eq!(
            clean_notes("## Overview\nReal guide.\n<think>now let me reconsider the"),
            "## Overview\nReal guide."
        );
        // Pure cut-off reasoning → empty, so guide_is_unusable rejects it.
        assert!(clean_notes("<think>I should start by analysing the").is_empty());
    }

    #[test]
    fn single_pass_prompt_force_closes_think_others_do_not() {
        // Single-pass pre-seeds a closed think block (zero reasoning).
        let sp = build_single_pass_prompt(
            "/models/lfm2.5-8b-a1b.gguf",
            &["a.docx".into()],
            "x",
            &guide_targets(300),
        );
        assert!(sp.contains("<|im_start|>assistant\n<think>\n\n</think>\n\n"));
        // So does the map: thinking inside its 420 tokens left no notes (Qwen, 2026-11-04).
        let mp = build_map_prompt("/models/lfm2.5-8b-a1b.gguf", "a.docx", 0, "x");
        assert!(mp.contains("<|im_start|>assistant\n<think>\n\n</think>\n\n"));
    }

    #[test]
    fn build_digest_uses_a_single_pass_when_the_corpus_fits_context() {
        let calls = std::cell::Cell::new(0usize);
        let generate = |_p: &str, _m: u32| {
            calls.set(calls.get() + 1);
            // A whole guide, questions included: nothing is missing, so nothing is topped up.
            Ok::<String, String>(
                "## Overview\nThis study guide covers cells, energy, atoms, and the chemical \
                 bonds between them, with key terms and several practice questions.\n\n\
                 ## Practice Questions\n1. What do cells make? Energy."
                    .to_string(),
            )
        };
        let sources = vec![
            StudySource {
                name: "a.pdf".to_string(),
                text: "Short biology notes about cells and the energy they produce.".to_string(),
            },
            StudySource {
                name: "b.pdf".to_string(),
                text: "Short chemistry notes about atoms and the bonds between them.".to_string(),
            },
        ];
        let digest = build_digest(
            &sources,
            "",
            DigestGoal::StudyGuide,
            "/models/qwen3-8b.gguf",
            8192,
            &generate,
            |_p| {},
        )
        .unwrap();
        // One single-pass guide call and nothing else: the request asked for no
        // flashcards or quiz, so no structuring pass runs.
        assert_eq!(
            calls.get(),
            1,
            "a small corpus with no extras asked for should be exactly one pass"
        );
        assert!(digest.guide_markdown.contains("study guide"));
        assert!(digest.chunk_count >= 1);
    }

    /// A long paste with an ordinary request: read in pieces because it is long,
    /// then answer what was asked — once. Reproduces 2026-09-16, where
    /// "summarise this in 5 bullets" became 20 passes, an hour, and a study guide.
    #[test]
    fn a_long_document_answers_the_request_instead_of_writing_a_guide() {
        let prompts = std::cell::RefCell::new(Vec::<String>::new());
        let generate = |p: &str, _m: u32| {
            prompts.borrow_mut().push(p.to_string());
            let reply = if p.contains("Their request:") {
                "- one\n- two\n- three\n- four\n- five".to_string()
            } else if p.contains("Rewrite them shorter") {
                "- condensed facts about the life and work of the subject, kept intact".to_string()
            } else {
                "- notes: born in Vermont, taught at a school for the deaf, married in 1905, \
                 First Lady from 1923 to 1929, later published poetry"
                    .to_string()
            };
            Ok::<String, String>(reply)
        };
        // Long enough that a small window cannot take it in one go.
        let paragraph = "Grace Coolidge was born in Burlington, Vermont, and taught at the \
            Clarke School for the Deaf before marrying Calvin Coolidge in 1905. ";
        let sources = vec![StudySource {
            name: "pasted.txt".to_string(),
            text: paragraph.repeat(400),
        }];

        let digest = build_digest(
            &sources,
            "summarise this in 5 bullets",
            DigestGoal::AnswerTask,
            "/models/qwen3-8b.gguf",
            4096,
            &generate,
            |_p| {},
        )
        .unwrap();

        let prompts = prompts.into_inner();
        let last = prompts.last().expect("at least one pass");
        assert!(
            last.contains("summarise this in 5 bullets"),
            "the final pass must be the person's own request"
        );
        assert!(
            !prompts.iter().any(|p| p.contains("Practice Questions")),
            "no pass may ask for a study guide when none was requested"
        );
        assert_eq!(digest.guide_markdown.matches("\n- ").count() + 1, 5);
        assert!(!digest.guide_markdown.contains("## Key Terms"));
    }

    /// The same document asked for study material still gets the guide, so the
    /// fix for ordinary requests cannot take the study path away.
    #[test]
    fn a_study_request_on_a_long_document_still_builds_the_guide() {
        let prompts = std::cell::RefCell::new(Vec::<String>::new());
        let generate = |p: &str, _m: u32| {
            prompts.borrow_mut().push(p.to_string());
            Ok::<String, String>(
                "## Overview\nThis study guide covers the subject's life, her teaching career \
                 and her years as First Lady, with key terms and practice questions."
                    .to_string(),
            )
        };
        let paragraph = "Grace Coolidge was born in Burlington, Vermont, and taught at the \
            Clarke School for the Deaf before marrying Calvin Coolidge in 1905. ";
        let sources = vec![StudySource {
            name: "pasted.txt".to_string(),
            text: paragraph.repeat(400),
        }];
        let digest = build_digest(
            &sources,
            "help me study this",
            DigestGoal::StudyGuide,
            "/models/qwen3-8b.gguf",
            4096,
            &generate,
            |_p| {},
        )
        .unwrap();
        assert!(!prompts.borrow().iter().any(|p| p.contains("Their request:")));
        assert!(digest.guide_markdown.contains("study guide"));
    }

    #[test]
    fn requested_extras_reads_the_users_own_words() {
        assert_eq!(
            requested_extras("help me study these for my exam on friday"),
            StudyExtras::default()
        );
        assert!(requested_extras("turn these slides into flashcards").flashcards);
        assert!(
            requested_extras("make me falshcards").flashcards,
            "typos count"
        );
        assert!(requested_extras("quiz me on this").quiz);
        assert!(requested_extras("give me practice questions").quiz);
        let both = requested_extras("flashcards and a quiz please");
        assert!(both.flashcards && both.quiz);
        assert!(requested_extras("hazme tarjetas de estudio").flashcards);
        assert!(requested_extras("un cuestionario de esto").quiz);
    }

    /// The pipeline ends with the written guide. Flashcards come only when asked, as
    /// an ordinary flashcards artifact after the guide, and never as a workspace.
    #[test]
    fn build_digest_adds_only_the_extras_the_request_asked_for() {
        // Whatever the extras pass is asked, the mock answers with a FULL
        // workspace-shaped object, so a quiz or plan leaking through would show.
        let structured = r#"{"type":"workspace","title":"Cells","plan":[{"text":"Read"}],
            "cards":[{"front":"ATP","back":"The energy currency of the cell"}],
            "questions":[{"question":"What makes ATP?","choices":["Mitochondria","Ribosomes"],"answerIndex":0}]}"#;
        let calls = std::cell::Cell::new(0usize);
        let generate = |_p: &str, _m: u32| {
            calls.set(calls.get() + 1);
            Ok::<String, String>(if calls.get() == 1 {
                "## Overview\nThis study guide covers cells, energy, atoms, and the chemical \
                 bonds between them, with key terms and several practice questions.\n\n\
                 ## Practice Questions\n1. What do cells make? Energy."
                    .to_string()
            } else {
                structured.to_string()
            })
        };
        let sources = vec![StudySource {
            name: "a.pdf".to_string(),
            text: "Short biology notes about cells and the energy they produce.".to_string(),
        }];
        let digest = build_digest(
            &sources,
            "make flashcards from this",
            DigestGoal::StudyGuide,
            "/models/qwen3-8b.gguf",
            8192,
            &generate,
            |_p| {},
        )
        .unwrap();
        assert_eq!(calls.get(), 2, "one guide pass and one extras pass");
        let out = &digest.guide_markdown;
        assert!(
            out.starts_with("## Overview"),
            "the written guide comes first"
        );
        assert!(out.contains("\"type\":\"flashcards\""));
        assert!(!out.contains("\"type\":\"quiz\""), "no quiz was asked for");
        assert!(!out.contains("\"type\":\"workspace\""), "never a workspace");
        assert!(!out.contains("\"plan\""), "no study plan was asked for");
    }

    #[test]
    fn build_digest_keeps_the_guide_alone_when_the_extras_come_back_broken() {
        let calls = std::cell::Cell::new(0usize);
        let generate = |_p: &str, _m: u32| {
            calls.set(calls.get() + 1);
            Ok::<String, String>(
                "## Overview\nThis study guide covers cells, energy, atoms, and the chemical \
                 bonds between them, with key terms and several practice questions."
                    .to_string(),
            )
        };
        let sources = vec![StudySource {
            name: "a.pdf".to_string(),
            text: "Short biology notes about cells and the energy they produce.".to_string(),
        }];
        let digest = build_digest(
            &sources,
            "quiz me",
            DigestGoal::StudyGuide,
            "/models/qwen3-8b.gguf",
            8192,
            &generate,
            |_p| {},
        )
        .unwrap();
        assert_eq!(calls.get(), 2, "the quiz was asked for, so the pass ran");
        assert!(
            !digest.guide_markdown.contains("greencube_artifact"),
            "a broken quiz is left out, never shown half-made"
        );
        assert!(digest.guide_markdown.contains("study guide"));
    }

    #[test]
    fn build_digest_falls_back_to_map_reduce_on_small_context() {
        let calls = std::cell::Cell::new(0usize);
        let generate = |_p: &str, _m: u32| {
            calls.set(calls.get() + 1);
            Ok::<String, String>(
                "Key points: cellular respiration breaks down glucose to release ATP energy \
                 through glycolysis, the citric acid cycle, and the electron transport chain."
                    .to_string(),
            )
        };
        // Distinct sentences (so dedup keeps them) + tiny context → many chunks,
        // forcing map passes plus a reduce: more than one model call.
        let big_text: String = (0..400)
            .map(|i| {
                format!("Fact {i}: concept {i} governs how system {i} behaves when stressed. ")
            })
            .collect();
        let sources = vec![StudySource {
            name: "notes.pdf".to_string(),
            text: big_text,
        }];
        let digest = build_digest(
            &sources,
            "",
            DigestGoal::StudyGuide,
            "/models/qwen3-8b.gguf",
            512,
            &generate,
            |_p| {},
        )
        .unwrap();
        // Several map calls + a reduce: well over two.
        assert!(
            calls.get() > 2,
            "small context should map-reduce with several calls"
        );
        assert!(!digest.guide_markdown.is_empty());
    }

    #[test]
    fn workspace_artifact_is_emitted_when_model_returns_valid_json() {
        let json = r#"{"type":"workspace","title":"Cells","summary":"Cell biology basics.",
          "plan":[{"text":"Review the organelles"}],
          "cards":[{"front":"What makes ATP?","back":"The mitochondria"}],
          "questions":[{"question":"Powerhouse of the cell?","choices":["Nucleus","Mitochondria"],"answerIndex":1,"explanation":"It makes ATP."}]}"#;
        // Model wraps the JSON in prose + a code fence — extract_json_object copes.
        let generate =
            |_p: &str, _m: u32| Ok::<String, String>(format!("Sure:\n```json\n{json}\n```"));
        let out =
            try_build_workspace_artifact("/models/qwen3-8b.gguf", "guide text", 400, &generate)
                .expect("valid workspace JSON should produce an artifact");
        assert!(out.starts_with("<greencube_artifact>"));
        assert!(out.contains("\"type\":\"workspace\""));
        assert!(out.contains("\"answerIndex\":1"));
        assert!(out.contains("Mitochondria"));
    }

    #[test]
    fn workspace_artifact_falls_back_when_json_is_invalid_or_incomplete() {
        // No JSON at all.
        let prose = |_p: &str, _m: u32| Ok::<String, String>("Sorry, just prose here.".to_string());
        assert!(try_build_workspace_artifact("/m.gguf", "guide", 400, &prose).is_none());
        // Valid JSON but missing required sections (no questions) → rejected.
        let partial = |_p: &str, _m: u32| {
            Ok::<String, String>(
                r#"{"type":"workspace","title":"x","plan":[{"text":"a"}],"cards":[{"front":"f","back":"b"}],"questions":[]}"#
                    .to_string(),
            )
        };
        assert!(try_build_workspace_artifact("/m.gguf", "guide", 400, &partial).is_none());
    }

    #[test]
    fn workspace_targets_scale_with_source_size_and_hold_a_floor() {
        // Thin doc → the floor (a real but short guide), low token cap.
        let tiny = workspace_targets(300);
        assert_eq!((tiny.plan, tiny.cards, tiny.questions), (3, 8, 4));
        assert!(
            tiny.max_tokens < WORKSPACE_OUTPUT_TOKENS,
            "tiny must be below the rich-doc ceiling"
        );
        // A near-empty doc still gets the sane minimum, never zero/degenerate.
        let empty = workspace_targets(0);
        assert_eq!((empty.plan, empty.cards, empty.questions), (3, 8, 4));
        // Big doc → the full structure and the ceiling cap.
        let big = workspace_targets(20_000);
        assert_eq!((big.plan, big.cards, big.questions), (7, 18, 12));
        assert_eq!(big.max_tokens, WORKSPACE_OUTPUT_TOKENS);
        // Monotonic: more material never yields fewer items or a smaller cap.
        let mid = workspace_targets(3_000);
        assert!(tiny.cards <= mid.cards && mid.cards <= big.cards);
        assert!(tiny.max_tokens <= mid.max_tokens && mid.max_tokens <= big.max_tokens);
    }

    #[test]
    fn guide_targets_scale_with_source_size_and_hold_a_floor() {
        // Same shape as workspace_targets — thin doc lands on the floor with a
        // small token cap; a big doc gets the full guide at the guide's ceiling.
        let tiny = guide_targets(300);
        assert_eq!((tiny.concepts, tiny.terms, tiny.questions), (3, 2, 2));
        assert!(
            tiny.max_tokens < 800,
            "tiny cap should be small, got {}",
            tiny.max_tokens
        );
        assert!(
            tiny.max_tokens < REDUCE_OUTPUT_TOKENS,
            "tiny must be below the large-doc ceiling"
        );
        // A near-empty doc still gets the sane minimum, never zero/degenerate.
        let empty = guide_targets(0);
        assert_eq!((empty.concepts, empty.terms, empty.questions), (3, 2, 2));
        // Big doc → the full structure, capped at the guide's own ceiling.
        let big = guide_targets(20_000);
        assert_eq!((big.concepts, big.terms, big.questions), (12, 6, 8));
        assert_eq!(big.max_tokens, REDUCE_OUTPUT_TOKENS);
        // Monotonic: more material never yields fewer points or a smaller cap.
        let mid = guide_targets(3_000);
        assert!(tiny.concepts <= mid.concepts && mid.concepts <= big.concepts);
        assert!(tiny.max_tokens <= mid.max_tokens && mid.max_tokens <= big.max_tokens);
    }

    #[test]
    fn single_pass_prompt_scales_sections_to_source_size() {
        // Thin doc → the floor counts as HARD ceilings ("at most"), no fixed "5-8".
        let thin = build_single_pass_prompt(
            "/models/lfm2.5-8b-a1b.gguf",
            &["a.docx".into()],
            "x",
            &guide_targets(300),
        );
        assert!(thin.contains("at most 3 key points"));
        assert!(thin.contains("at most 2 active-recall questions"));
        assert!(
            !thin.contains("Practice Questions — 5-8"),
            "fixed question count should be gone"
        );
        // Restraint: a hard limit + an explicit no-pad / always-include-quiz rule.
        assert!(thin.to_lowercase().contains("do not exceed any count"));
        assert!(thin.contains("Practice Questions"));
        // Big doc → the fuller counts (didn't just shrink everything).
        let big = build_single_pass_prompt(
            "/models/lfm2.5-8b-a1b.gguf",
            &["a.docx".into()],
            "x",
            &guide_targets(20_000),
        );
        assert!(big.contains("at most 12 key points"));
        assert!(big.contains("at most 8 active-recall questions"));
    }

    #[test]
    fn workspace_prompt_demands_real_choices_not_letter_placeholders() {
        // The bug was the example showing literal ["a","b","c","d"], which small
        // models copied verbatim. The prompt must use fill-me placeholders and
        // forbid letter placeholders outright.
        let targets = workspace_targets(300);
        let p = build_workspace_prompt("/models/lfm2.5-8b-a1b.gguf", "guide", &targets);
        assert!(
            !p.contains("\"a\",\"b\",\"c\",\"d\""),
            "must not seed literal letter choices"
        );
        assert!(
            p.contains("<real option>"),
            "choices should be fill-me placeholders"
        );
        assert!(p.to_lowercase().contains("never output letter"));
        // Targets are surfaced to the model so the artifact scales.
        assert!(p.contains("8 flashcard(s)") && p.contains("4 question(s)"));
    }

    #[test]
    fn refusal_and_unusable_detection_blocks_sentinel_leak() {
        // The "(no notes)" sentinel and its variants must never survive as notes
        // or as the final guide — that's the garbage the user saw.
        for refusal in [
            "(no notes)",
            "(No notes.)",
            "no notes",
            "No studyable content.",
            "   ",
        ] {
            assert!(
                note_is_empty_or_refusal(refusal),
                "should reject: {refusal:?}"
            );
        }
        assert!(!note_is_empty_or_refusal(
            "- Mitochondria generate ATP via oxidative phosphorylation."
        ));

        assert!(guide_is_unusable("(no notes)"));
        assert!(guide_is_unusable(""));
        assert!(guide_is_unusable("nothing useful here")); // < 60 alnum chars
        assert!(!guide_is_unusable(
            "## Overview\nCovers cellular respiration: glycolysis, the citric acid cycle, \
             and the electron transport chain, with ATP yields at each stage."
        ));
    }

    #[test]
    fn map_prompt_uses_gemma_format_for_gemma_models() {
        let p = build_map_prompt("/models/gemma-4-9b.gguf", "notes.pdf", 0, "content");
        assert!(p.contains("<|turn>"));
        let q = build_map_prompt("/models/qwen3-8b.gguf", "notes.pdf", 0, "content");
        assert!(q.contains("<|im_start|>"));
    }

    #[test]
    fn a_folding_round_that_shrinks_nothing_goes_straight_to_the_guide() {
        // Two blocks that fit the budget one at a time but not together, and
        // an engine that writes as much as it reads (E4B, 2026-10-19): every
        // round turns two blocks into two. It used to go round to the depth
        // limit, rewriting the same notes; now one round, then the guide.
        let calls = std::cell::Cell::new(0);
        let generate = |_prompt: &str, _max: u32| -> Result<String, String> {
            calls.set(calls.get() + 1);
            Ok("x".repeat(600))
        };
        let notes = vec!["a".repeat(600), "b".repeat(600)];
        let guide = super::reduce_notes(&notes, &["ch.txt".to_string()], "/m/gemma-4-E4B.gguf", 1_000, &generate, 0).unwrap();
        assert!(!guide.is_empty());
        assert!(calls.get() <= 3, "passes: {}", calls.get());
        assert_eq!(super::next_reduce_depth(5, 2, 0), 1);
        assert_eq!(super::next_reduce_depth(2, 2, 0), super::MAX_REDUCE_DEPTH);
    }

    #[test]
    fn a_guide_cut_by_its_length_limit_ends_at_its_last_whole_line() {
        let cut = "## Términos
*   **Bandera:** roja, amarilla y morada.
*   **Fueros Vascos:** abolidos por la Ley";
        assert_eq!(super::without_cut_last_line(cut), "## Términos
*   **Bandera:** roja, amarilla y morada.");
        let whole = "## Summary
The republic ended in 1939.";
        assert_eq!(super::without_cut_last_line(whole), whole);
        // A single unfinished line is kept: better than nothing.
        assert_eq!(super::without_cut_last_line("only one line without an end"), "only one line without an end");
        assert_eq!(super::without_cut_last_line("Intro.
## Key terms"), "Intro.
## Key terms");
        // A bare bullet or a label whose text never came is cut too (E2B, 2026-11-04).
        assert_eq!(super::without_cut_last_line("- MAM: the ER contact.\n*   **GRP75:**"), "- MAM: the ER contact.");
        assert_eq!(super::without_cut_last_line("- MAM: the ER contact.\n*"), "- MAM: the ER contact.");
        assert_eq!(super::without_cut_last_line("Founded in\n1939."), "Founded in\n1939.");
        // Closing fences and formulas are whole; a lone "3." is not.
        for whole in ["Code:\n```\nx = 1\n```", "Formula:\n$$\nE = mc^2\n$$", "Ver:\n\\[ a^2 \\]"] {
            assert_eq!(super::without_cut_last_line(whole), whole);
        }
        assert_eq!(super::without_cut_last_line("1. Uno.\n2."), "1. Uno.");
        assert!(super::has_practice_questions("## Practice Questions\n1. Explain the role of ATP."));
        assert!(!super::has_practice_questions("## Practice Questions\n\nCells make energy."));
    }

    #[test]
    fn flashcards_written_as_lines_become_the_card() {
        let asked = StudyExtras { flashcards: true, ..StudyExtras::default() };
        let answer = "Aquí tienes tarjetas de estudio:

*   **Revolución Industrial:** paso a la fabricación con máquinas.
*   **Inicio:** Gran Bretaña, hacia 1760.
*   **James Watt:**
    *   Mejoró la máquina de vapor (1778).
    *   Con Matthew Boulton.

Repasa cada una.";
        let out = super::with_flashcards_card(answer.to_string(), asked);
        assert!(out.starts_with("Aquí tienes tarjetas de estudio:

<greencube_artifact>"), "{out}");
        assert!(out.contains(r#"{"front":"Inicio","back":"Gran Bretaña, hacia 1760."}"#), "{out}");
        assert!(out.contains(r#"{"front":"James Watt","back":"Mejoró la máquina de vapor (1778).\nCon Matthew Boulton."}"#), "{out}");
        assert!(out.ends_with("Repasa cada una."));
        assert!(out.contains("Tarjetas de estudio"));
        // Not asked for, or too few lines: the answer as written.
        assert_eq!(super::with_flashcards_card(answer.to_string(), StudyExtras::default()), answer);
        let two = "- **A:** one
- **B:** two";
        assert_eq!(super::with_flashcards_card(two.to_string(), asked), two);
    }

    #[test]
    fn flashcards_written_as_questions_and_answers_pair_up() {
        let asked = StudyExtras { flashcards: true, ..StudyExtras::default() };
        let answer = "Tarjetas:\n\n- **Pregunta 1:** ¿Cuándo empezó la República?\n- **Respuesta:** En 1931.\n\
                      - **Pregunta 2:** ¿Quién presidió el primer gobierno?\n- **Respuesta:** Niceto Alcalá-Zamora.\n\
                      - **Front:** What ended it? **Back:** The Civil War.";
        let out = super::with_flashcards_card(answer.to_string(), asked);
        assert!(out.contains(r#"{"front":"¿Cuándo empezó la República?","back":"En 1931."}"#), "{out}");
        assert!(out.contains(r#"{"front":"¿Quién presidió el primer gobierno?","back":"Niceto Alcalá-Zamora."}"#), "{out}");
        assert!(out.contains(r#"{"front":"What ended it?","back":"The Civil War."}"#), "{out}");
        assert!(!out.contains(r#""front":"Respuesta""#) && !out.contains(r#""front":"Pregunta"#), "{out}");
        // A gene called A is a term, not an answer.
        let genes = "- **A:** dominant allele.\n- **a:** recessive allele.\n- **Aa:** heterozygous.";
        let out = super::with_flashcards_card(genes.to_string(), asked);
        assert!(out.contains(r#"{"front":"A","back":"dominant allele."}"#), "{out}");
        // A term too long for the front stays in the answer.
        let long = format!("- **{}:** too long.\n- **B:** two.\n- **C:** three.\n- **D:** four.", "x".repeat(90));
        let out = super::with_flashcards_card(long, asked);
        assert!(out.contains("too long."), "{out}");
    }

    #[test]
    fn flashcards_written_as_labelled_groups_become_cards_that_fit() {
        let asked = StudyExtras { flashcards: true, ..StudyExtras::default() };
        // A bold label and plain facts under it: the label is the front, the number goes.
        let long = "x".repeat(200);
        let answer = format!(
            "Aquí tienes tarjetas:\n\n**Tarjeta 1: Las causas**\n*   Primera causa.\n*   Segunda causa.\n\n\
             **Tarjeta 2: Los cambios**\n*   {long} uno.\n*   {long} dos.\n\n**Card sorting**\n*   Por fechas.\n\nSuerte."
        );
        let out = super::with_flashcards_card(answer, asked);
        assert!(out.contains(r#"{"front":"Las causas","back":"Primera causa.\nSegunda causa."}"#), "{out}");
        // Too much for one card: split, so nothing is cut off.
        assert!(out.contains(r#""front":"Los cambios (1/2)""#) && out.contains(r#""front":"Los cambios (2/2)""#), "{out}");
        // A label that is not "Card <number>" keeps its words.
        assert!(out.contains(r#"{"front":"Card sorting","back":"Por fechas."}"#), "{out}");
        assert!(out.starts_with("Aquí tienes tarjetas:\n\n<greencube_artifact>") && out.ends_with("Suerte."), "{out}");

        // Labels over "**Term:**" lines only group them, and labels left empty go.
        let answer = "Tarjetas:\n\n**Tarjeta 1**\n\n- **Inicio:** 1760.\n- **Lugar:** Gran Bretaña.\n- **Motor:** vapor.\n\n\
                      **Tarjeta 2**\n**Tarjeta 3**\n## Notas\nRepasa el motor.";
        let out = super::with_flashcards_card(answer.to_string(), asked);
        assert!(!out.contains("Tarjeta 1") && !out.contains("Tarjeta 2") && !out.contains("Tarjeta 3"), "{out}");
        assert!(out.contains(r#"{"front":"Inicio","back":"1760."}"#), "{out}");
        assert!(out.ends_with("## Notas\nRepasa el motor."), "a heading with text under it stays: {out}");

        // A numbered label with a name says whose terms they are; a plain title does not.
        let answer = "**Tarjeta 1: La República**\n- **Inicio:** 1931.\n- **Fin:** 1939.\n\n**Flashcards**\n- **Lugar:** España.";
        let out = super::with_flashcards_card(answer.to_string(), asked);
        assert!(out.contains(r#"{"front":"La República: Inicio","back":"1931."}"#), "{out}");
        assert!(out.contains(r#"{"front":"La República: Fin","back":"1939."}"#), "{out}");
        assert!(out.contains(r#"{"front":"Lugar","back":"España."}"#), "{out}");
    }

    #[test]
    fn a_guide_that_ran_out_before_its_questions_gets_them_from_a_short_pass() {
        let guide = "## 1. Resumen\nLa República empezó en 1931.\n\n## 3. Términos clave\n\
                     *   **Frente Popular:** coalición de 1936.\n\n## 3. Key Terms\n\n*";
        let prompts = std::cell::RefCell::new(Vec::new());
        let generate = |p: &str, _m: u32| {
            prompts.borrow_mut().push(p.to_string());
            Ok::<String, String>("Claro, aquí tienes:\n\n## Preguntas\n1. ¿Cuándo empezó la República? En 1931.\n2. ¿Qué fue el Frente Popular? Una coalición.".to_string())
        };
        let out = super::finish_guide("/m/gemma-4-E2B.gguf", guide.to_string(), 3_000, StudyExtras::default(), &generate);
        assert_eq!(prompts.borrow().len(), 1);
        assert!(prompts.borrow()[0].contains("Spanish"), "the questions follow the guide's language");
        assert!(out.ends_with("## 4. Preguntas de repaso\n\n1. ¿Cuándo empezó la República? En 1931.\n2. ¿Qué fue el Frente Popular? Una coalición."), "{out}");
        assert!(!out.contains("Key Terms"), "the empty repeated heading went: {out}");
        assert!(!out.contains("Claro"));
        // A guide that has its questions costs nothing more.
        let whole = "## Overview\nCells.\n\n## Practice Questions\n1. What is a cell? The unit of life.";
        assert_eq!(super::finish_guide("/m/gemma-4-E2B.gguf", whole.to_string(), 3_000, StudyExtras::default(), &generate), whole);
        assert_eq!(prompts.borrow().len(), 1);
        // A pass that writes no questions leaves the guide as it was.
        let none = |_p: &str, _m: u32| Ok::<String, String>("No puedo.".to_string());
        let kept = super::finish_guide("/m/gemma-4-E2B.gguf", "## Overview\nCells.".to_string(), 3_000, StudyExtras::default(), &none);
        assert_eq!(kept, "## Overview\nCells.");
    }
}

#[cfg(test)]
mod record_sections {
    /// A file of repeated records: the record named in the question, alone. A list of
    /// people under a repeated label is no record.
    #[test]
    fn one_record_is_read_and_a_list_is_not_a_record() {
        let reports = "Pupil: Sofia Navarro     Class: 5B\nClass teacher's comment\nSofia reads chapter books now.\n\nPupil: Daniel Mensah     Class: 5B\nClass teacher's comment\nSome written work is hard to read; slow down with handwriting.\n\nPupil: Emma Hall     Class: 5B\nClass teacher's comment\nCheck answers for careless slips.";
        let chunks = vec![("reports.pdf".to_string(), 0u32, reports.to_string())];
        let picked = super::only_the_record_naming(&chunks, "what did the teacher write about Daniel?").expect("his record");
        assert!(picked[0].2.contains("handwriting") && !picked[0].2.contains("chapter books") && !picked[0].2.contains("careless"), "{}", picked[0].2);
        assert!(super::only_the_record_naming(&chunks, "what does emma need to work on").unwrap()[0].2.contains("careless"));
        assert!(super::only_the_record_naming(&chunks, "who has the best grades?").is_none(), "no name asked");
        let minutes = "Meeting 1\nPresent: Helen Okafor, Ben Larsen, Clara Diaz\nBudget agreed.\nMeeting 2\nPresent: Helen Okafor, Clara Diaz\nApologies: Ben Larsen\nFair planned.";
        let chunks = vec![("minutes.pdf".to_string(), 0u32, minutes.to_string())];
        assert!(super::only_the_record_naming(&chunks, "how many meetings did Ben Larsen miss?").is_none(), "attendance lists are not records");
        let apologies = "Meeting 1
Apologies: Ben Larsen
Budget agreed.
Meeting 2
Apologies: Clara Diaz
Fair planned.
Meeting 3
Apologies: Ben Larsen
Benches bought.";
        let chunks = vec![("minutes.pdf".to_string(), 0u32, apologies.to_string())];
        assert!(super::only_the_record_naming(&chunks, "how many meetings did Ben Larsen miss?").is_none(), "a name that repeats under a label is no record");
    }
}

#[cfg(test)]
mod later_changes {
    /// A section a later passage replaces is marked where it stands.
    #[test]
    fn a_replaced_section_is_marked() {
        assert_eq!(super::section_replaced_in("From 1 March 2026, Section 7.2 is replaced as follows: up to three days"), Some("7.2".to_string()));
        assert_eq!(super::section_replaced_in("the mileage rate in Section 13.4 is increased to EUR 0.32 per kilometre"), Some("13.4".to_string()));
        assert_eq!(super::section_replaced_in("La cláusula 5 queda modificada en los siguientes términos"), Some("5".to_string()));
        assert_eq!(super::section_replaced_in("Section 7.2 explains remote work"), None, "no change said");
        let handbook = "7.2 Number of remote days\nEligible employees may work remotely for up to two remote days per week, everyone agrees.\n\n19.2 Update 2026/02: Remote working\nFrom 1 March 2026, Section 7.2 is replaced as follows: employees may work remotely for up to three remote days per week.";
        let chunks = vec![("handbook.pdf".to_string(), 0u32, handbook.to_string())];
        let material = super::select_passages(&chunks, "how many remote days per week may employees work remotely", 4_000).expect("passages");
        assert!(material.contains("two remote days per week, everyone agrees. [section 7.2 was changed later in this document: \"From 1 March 2026, Section 7.2 is replaced as follows"), "{material}");
        assert_eq!(material.matches("was changed later").count(), 1, "the update itself is not marked: {material}");
        assert_eq!(super::section_replaced_in("the annual leave entitlement in Section 4.2 is increased from 23 to"), Some("4.2".to_string()));
        // The update is quoted even when only the old section was picked.
        let long = format!("4.2 Annual leave
Full-time staff get 23 days of paid annual leave every year, it says here.
{}
19.1 Update
From January the leave entitlement in Section 4.2 is increased from 23 to 25 days for full-time staff.", (0..60).map(|n| format!("Filler line number {n} about the canteen menu and parking rules.")).collect::<Vec<_>>().join("
"));
        let chunks = vec![("handbook.pdf".to_string(), 0u32, long)];
        let material = super::select_passages(&chunks, "how many days of paid annual leave do full-time staff get", 600).expect("passages");
        assert!(material.contains("23 days") && material.contains("increased from 23 to"), "{material}");
    }
}
