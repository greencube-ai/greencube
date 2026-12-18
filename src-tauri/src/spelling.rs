//! Typing mistakes in a message, repaired before the engine reads it.
//!
//! Small engines read a misspelt word as an unknown thing: "who composd the
//! four seasns violin concertos" got a different composer, "how many teath
//! does an adult humn have" was answered about teaspoons of blood (2026-10-18,
//! all three catalog engines; typos were 8 of their 12 wrong answers).
//!
//! The repair is code, not instructions, and uses the engine in front of us:
//! - a word is known when the engine's own vocabulary has it as a whole word
//!   (any engine, any language it was trained on; no word list to ship);
//! - an unknown word gets the known words one or two letters away;
//! - the engine itself reads the message with each of them, and a word is
//!   only replaced when the engine finds the repaired message clearly more
//!   likely than what was typed. Context decides: "teath" next to "adult
//!   human" is "teeth", not "teach" or "death". A rare but right word the
//!   engine knows in pieces ("concertos") reads as likely as it is, so it stays.
//!
//! The person's words are kept as typed on screen and in the chat; only what
//! the engine reads is repaired.

use crate::llm_text::ModelText;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use crate::llm_text::AddBos;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::token::LlamaToken;

/// How sure the engine must be before a word is replaced, in log-likelihood
/// of the whole message (nats), and what each changed letter costs.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub margin: f64,
    pub per_edit: f64,
    pub max_candidates: usize,
    /// How many tokens after the changed word are read for each version; 0 reads to
    /// the end of the message.
    pub tail: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { margin: 10.0, per_edit: 5.0, max_candidates: MAX_VERSIONS - 1, tail: 0 }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Repair {
    pub text: String,
    /// (as typed, as read)
    pub changes: Vec<(String, String)>,
    /// Words that looked unknown, repaired or not.
    pub suspects: usize,
}

/// Longer messages are pastes (essays, documents, code): left as they are.
const MAX_WORDS: usize = 60;

/// The engine's whole words, lower-cased: for membership, and by length (in
/// letters, accents folded) for finding near words, most common first (lower
/// token ids).
struct Words {
    known: HashSet<String>,
    known_folded: HashSet<String>,
    by_len: Vec<Vec<(String, Vec<char>)>>,
}

fn fold(word: &str) -> String {
    word.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

fn words_of(model: &LlamaModel) -> Arc<Words> {
    // The address alone could be reused by the next engine loaded; its size
    // and vocabulary tell two engines apart.
    static CACHE: OnceLock<Mutex<HashMap<(usize, u64, i32), Arc<Words>>>> = OnceLock::new();
    let key = (model as *const LlamaModel as usize, model.size(), model.n_vocab());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(words) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return words;
    }
    let mut known = HashSet::new();
    let mut by_len: Vec<Vec<(String, Vec<char>)>> = Vec::new();
    for (_, piece) in model.tokens(false) {
        let Ok(piece) = String::from_utf8(piece) else { continue };
        let Some(rest) = piece.strip_prefix(' ') else { continue };
        if rest.chars().count() < 2 || !rest.chars().all(char::is_alphabetic) {
            continue;
        }
        let lower = crate::text_safe::lower(&rest);
        if !known.insert(lower.clone()) {
            continue;
        }
        let chars: Vec<char> = fold(&lower).chars().collect();
        if by_len.len() <= chars.len() {
            by_len.resize_with(chars.len() + 1, Vec::new);
        }
        by_len[chars.len()].push((lower, chars));
    }
    let known_folded = known.iter().map(|w| fold(w)).collect();
    let words = Arc::new(Words { known, known_folded, by_len });
    if let Ok(mut c) = cache.lock() {
        // One engine at a time is loaded; an old entry is a dead address.
        c.clear();
        c.insert(key, words.clone());
    }
    words
}

/// Build the engine's word list ahead of the first message that needs it.
pub fn warm(model: &LlamaModel) {
    let started = std::time::Instant::now();
    let words = words_of(model);
    log::info!("Spelling: {} words from the engine's vocabulary in {} ms", words.known.len(), started.elapsed().as_millis());
}

/// Optimal-string-alignment distance (insert, delete, change, swap two
/// neighbours), or None past `max`.
fn distance(a: &[char], b: &[char], max: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let (n, m) = (a.len(), b.len());
    let mut rows = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        rows[0][j] = j;
    }
    for i in 1..=n {
        let mut row_min = usize::MAX;
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut d = (rows[i - 1][j] + 1).min(rows[i][j - 1] + 1).min(rows[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = d;
            row_min = row_min.min(d);
        }
        if row_min > max {
            return None;
        }
    }
    (rows[n][m] <= max).then_some(rows[n][m])
}

/// A word worth checking: letters only, three or more, and not a name the
/// person capitalised on purpose (mid-sentence) or an acronym.
struct Suspect {
    start: usize,
    end: usize,
    word: String,
}

/// Where a message asks about a word as a word: "com es diu estómac en anglès?", "how do you say ventricle", "qué
/// significa X". The word is spelt as they mean it: the repair read "estómac" as "estima" and the answer was about
/// estimates (m93 Cube 2B, 10 Dec).
fn asked_about(text: &str) -> Vec<(usize, usize)> {
    let lower = text.to_lowercase();
    if lower.len() != text.len() {
        return Vec::new();
    }
    const ASKS: &[&str] = &[
        "com es diu ", "com se diu ", "com es deia ", "como se dice ", "cómo se dice ", "como se escribe ", "cómo se escribe ", "como se llama ", "cómo se llama ",
        "how do you say ", "how do u say ", "how to say ", "how do you spell ", "how do u spell ", "what does ", "whats the word for ", "what's the word for ",
        "what is the word for ", "que significa ", "qué significa ", "que vol dir ", "què vol dir ", "que significa ", "comment dit-on ", "como se diz ",
        "word for ", "palabra ", "paraula ",
    ];
    const ENDS: &[&str] = &[" en ", " in ", " al ", " a l", " to ", " mean", "?", ".", ",", ":", "!", "\n"];
    let mut spans = Vec::new();
    for ask in ASKS {
        let mut from = 0;
        while let Some(at) = lower[from..].find(ask) {
            let start = from + at + ask.len();
            let rest = &lower[start..];
            let len = ENDS.iter().filter_map(|e| rest.find(e)).min().unwrap_or(rest.len()).min(60);
            spans.push((start, start + len));
            from = start;
        }
    }
    spans
}

fn suspects(text: &str, words: &Words) -> Vec<Suspect> {
    let asked = asked_about(text);
    let mut out = Vec::new();
    let mut sentence_start = true;
    let mut offset = 0;
    for chunk in text.split_inclusive(char::is_whitespace) {
        let chunk_start = offset;
        offset += chunk.len();
        let trimmed_end = chunk.trim_end();
        let lead = trimmed_end.len() - trimmed_end.trim_start_matches(|c: char| "¿¡\"'(«“".contains(c)).len();
        let core = trimmed_end[lead..].trim_end_matches(|c: char| "?!.,;:\"')»”…".contains(c));
        let starts_here = sentence_start;
        sentence_start = trimmed_end.ends_with(['.', '!', '?']) || trimmed_end.is_empty() && sentence_start;
        if core.is_empty() || !core.chars().all(char::is_alphabetic) {
            continue;
        }
        let letters = core.chars().count();
        if letters < 3 {
            continue;
        }
        let uppers = core.chars().filter(|c| c.is_uppercase()).count();
        let first_upper = core.chars().next().is_some_and(char::is_uppercase);
        if uppers > 1 || (first_upper && !starts_here) {
            continue;
        }
        let lower = crate::text_safe::lower(&core);
        if is_known(&lower, words) {
            continue;
        }
        let start = chunk_start + lead;
        // In quotes, or the word asked about: kept as typed.
        if trimmed_end[..lead].contains(['"', '\'', '«', '“']) || asked.iter().any(|&(from, to)| start >= from && start < to) {
            continue;
        }
        out.push(Suspect { start, end: start + core.len(), word: core.to_string() });
    }
    out
}

/// A word the engine knows whole, has written itself, or that is a Spanish
/// order with its pronoun attached. Correct words kept in pieces by the
/// vocabulary ("hazme", "explícame", "fotosíntesis") were each scored for
/// nothing, about a second apiece before every answer: 0 of 1-7 suspects
/// repaired in 1-21 s on the robot's correct messages (2026-10-29).
///
/// No plural rule: the vocabulary is full of word pieces ("sud", "mall"), so
/// "sudes" and "malles" passed as plurals and 19 of 512 real typos went
/// unrepaired on E4B. Plurals are learned from the engines' replies instead.
fn is_known(lower: &str, words: &Words) -> bool {
    let has = |word: &str| {
        let folded = fold(word);
        words.known_folded.contains(&folded) || written_contains(&folded)
    };
    if words.known.contains(lower) || has(lower) {
        return true;
    }
    let folded = fold(lower);
    let accented = folded != lower;
    ["melo", "mela", "selo", "sela", "telo", "tela", "nos", "me", "te", "lo", "la", "le"].iter().any(|ending| {
        folded.strip_suffix(ending).is_some_and(|stem| {
            // Only where Spanish attaches one: an order whose stress needs an
            // accent ("explícame"), an infinitive ("hacerme"), or one of the
            // short irregular orders ("hazme", "dime"). "detale" and
            // "planete" are typos, not orders.
            let shaped = accented
                || stem.ends_with("ar")
                || stem.ends_with("er")
                || stem.ends_with("ir")
                || matches!(stem, "haz" | "pon" | "di" | "ten" | "ven" | "sal");
            shaped && stem.chars().count() >= 2 && (has(stem) || matches!(stem, "haz" | "pon" | "di" | "ten" | "ven" | "sal"))
        })
    })
}

/// Words engines have written in their own replies, folded: real words,
/// whatever pieces the vocabulary keeps them in. Kept across launches in a
/// file of their own (`remember_words_in`), so a word is checked at most until
/// an engine has used it once.
fn written_words() -> &'static Mutex<HashSet<String>> {
    static WRITTEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    WRITTEN.get_or_init(|| Mutex::new(HashSet::new()))
}

fn written_contains(folded: &str) -> bool {
    written_words().lock().is_ok_and(|words| words.contains(folded))
}

fn written_store() -> &'static OnceLock<std::path::PathBuf> {
    static STORE: OnceLock<std::path::PathBuf> = OnceLock::new();
    &STORE
}

/// Words the catalogue's engines wrote in their answers to the robot's questions
/// (2026-11-04), known from the first message. A new user's correct words ("salgo",
/// "pulmones", "bachillerato") were each scored for nothing, about a second apiece, until
/// an engine had used them twice: on 40 unseen student messages these took the words
/// suspected from 25 to 17 and missed 3 more of 512 typos, all real words ("dos", "lago").
const SEED_WORDS: &str = include_str!("spelling_seed.txt");

/// Where the engines' written words are kept; read once at launch, with the seed.
pub fn keep_written_words_in(path: std::path::PathBuf) {
    if let Ok(mut words) = written_words().lock() {
        words.extend(SEED_WORDS.lines().map(str::trim).filter(|w| w.chars().count() >= 3).map(str::to_string));
    }
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(mut words) = written_words().lock() {
            words.extend(text.lines().map(str::trim).filter(|w| !w.is_empty()).map(str::to_string));
        }
    }
    written_store().set(path).ok();
}

/// No more than this many written words are kept.
const MAX_WRITTEN_WORDS: usize = 60_000;

/// Words seen in one reply so far: a word is learned at its second reply.
fn seen_once() -> &'static Mutex<HashSet<String>> {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(HashSet::new()))
}

/// The words of a finished reply, remembered as real words once a second
/// reply uses them too. A word the person typed in the message being answered
/// is left out: an engine quoting a typo back ("did you mean teeth, not
/// teath?") must not make the typo a word; and a typo echoed from an earlier
/// turn, or one the engine made itself, shows up in one reply, not two
/// (review, 2026-10-29).
pub fn remember_words_in(reply: &str, message: &str) {
    let typed: HashSet<String> = message
        .split(|c: char| !c.is_alphabetic())
        .map(|w| fold(&w.to_lowercase()))
        .collect();
    let in_reply: HashSet<String> = reply
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3)
        .map(|w| fold(&w.to_lowercase()))
        .filter(|w| !typed.contains(w))
        .collect();
    let mut new_words = Vec::new();
    if let (Ok(mut words), Ok(mut once)) = (written_words().lock(), seen_once().lock()) {
        for folded in in_reply {
            if words.len() >= MAX_WRITTEN_WORDS || words.contains(&folded) {
                continue;
            }
            if once.remove(&folded) {
                words.insert(folded.clone());
                new_words.push(folded);
            } else if once.len() < MAX_WRITTEN_WORDS {
                once.insert(folded);
            }
        }
    }
    if new_words.is_empty() {
        return;
    }
    if let Some(path) = written_store().get() {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(format!("{}\n", new_words.join("\n")).as_bytes());
        }
    }
}

fn candidates(word: &str, words: &Words, limit: usize) -> Vec<(String, usize)> {
    let lower: Vec<char> = fold(&word.to_lowercase()).chars().collect();
    let max = if lower.len() <= 4 { 1 } else { 2 };
    let mut found: Vec<(usize, usize, &str)> = Vec::new();
    let lo = lower.len().saturating_sub(max);
    let hi = (lower.len() + max).min(words.by_len.len().saturating_sub(1));
    for len in lo..=hi {
        for (rank, (candidate, chars)) in words.by_len[len].iter().enumerate() {
            if let Some(d) = distance(&lower, chars, max) {
                found.push((d, rank, candidate));
            }
        }
    }
    found.sort_by_key(|&(d, rank, _)| (d, rank));
    found.into_iter().take(limit).map(|(d, _, w)| (w.to_string(), d)).collect()
}

/// The candidate written the way the person wrote the word (a capital first
/// letter stays).
fn shaped_like(candidate: &str, typed: &str) -> String {
    if typed.chars().next().is_some_and(char::is_uppercase) {
        let mut chars = candidate.chars();
        chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
    } else {
        candidate.to_string()
    }
}

/// The message as the engine reads it: a user turn in its chat format, the
/// way chat frames it (the engine's own template, or GreenCube's adapter for
/// its family). A chat engine judges bare text oddly, the first word most.
fn framed_tokens(model: &LlamaModel, model_path: &str, text: &str) -> Option<Vec<LlamaToken>> {
    let framed = crate::models::render_chat_prompt(Some(model), model_path, "", &[], text)
        .or_else(|_| crate::models::render_chat_prompt(None, model_path, "", &[], text))
        .ok()?;
    // Up to the end of the message: the turn's closing marks swing by several
    // points from one version to the next and say nothing about spelling.
    let end = framed.rfind(text).map(|at| at + text.len())?;
    model.str_to_token(&framed[..end], AddBos::Always).ok()
}

/// Every version of a message is read in one pass, each as its own sequence:
/// the message as typed plus up to `max_candidates` repairs. The right word was
/// among the first five near words for 149 of 151 typos (2026-10-18); the
/// first five fixed all but 2 of what eight fixed, with no more mistakes.
const MAX_VERSIONS: usize = 6;
/// The pass holds them all; a message past this many tokens is not repaired.
const SCORING_WINDOW: u32 = 2_048;
/// Tokens read at a time. Every one of them asks for a whole row of scores, a number for each word of the
/// vocabulary: 512 at a time (llama.cpp's own) ask for 540 MB with Gemma's 262,144 words, 64 ask for 67 MB. The
/// middle time for a message went from 630 to 529 ms (E2B, 14 Dec); a slow first one, seconds long, still happens.
const SCORING_PIECE: u32 = 64;

/// A small context of its own, with a plain 16-bit cache: the chat's 8-bit
/// cache moved the same message's score by up to a couple of points between
/// runs, as much as a typo is worth. Flash attention explicitly off: left to
/// llama.cpp it switches on wherever the chip supports it, and a 16-bit cache
/// with flash attention hung E4B in 4 of 16 runs on Hector's laptop (Intel
/// graphics), never without it (Pawel's round 2, 2026-10-16).
fn scoring_context<'a>(backend: &LlamaBackend, model: &'a LlamaModel) -> Option<LlamaContext<'a>> {
    let threads = std::thread::available_parallelism().map(|n| (n.get() / 2).max(1)).unwrap_or(4) as i32;
    let params = LlamaContextParams::default()
        .with_n_ctx(std::num::NonZeroU32::new(SCORING_WINDOW))
        .with_n_batch(SCORING_WINDOW)
        .with_n_ubatch(SCORING_PIECE)
        .with_n_seq_max(MAX_VERSIONS as u32)
        .with_kv_unified(true)
        // 0 == LLAMA_FLASH_ATTN_TYPE_DISABLED.
        .with_flash_attention_policy(0)
        .with_n_threads(threads)
        .with_n_threads_batch(threads);
    // The engine on the processor: nothing sent to the graphics chip (see `inference::on_processor_only`).
    let params = crate::inference::on_processor_only(params);
    model.new_context(backend, params).ok()
}

/// log P(token) from one row of logits. Single precision: plenty for a
/// score, and several times faster over a vocabulary of a quarter million.
fn log_prob(logits: &[f32], token: LlamaToken) -> f64 {
    let Some(&tok_logit) = logits.get(token.0 as usize) else {
        return f64::NEG_INFINITY;
    };
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let total: f32 = logits.iter().map(|&l| (l - max).exp()).sum();
    f64::from(tok_logit - max - total.ln())
}

/// How likely the engine finds each version from token `from` on. Every
/// version shares its first `from` tokens (the turn's opening and the words
/// before the change), so those are read once, copied to the other versions,
/// and only the endings are read after.
fn log_likelihoods(ctx: &mut LlamaContext, versions: &[&[LlamaToken]], from: usize) -> Option<Vec<f64>> {
    let total: usize = versions.iter().map(|v| v.len()).sum();
    if versions.is_empty() || versions.len() > MAX_VERSIONS || total > SCORING_WINDOW as usize {
        return None;
    }
    let shortest = versions.iter().map(|v| v.len()).min()?;
    let from = from.clamp(1, shortest.saturating_sub(1).max(1));
    if versions.iter().any(|v| v.len() <= from || v[..from] != versions[0][..from]) {
        return None;
    }
    ctx.clear_kv_cache();
    // The shared start, once; its last row scores every version's first new token.
    let mut batch = LlamaBatch::new(from, 1);
    for (i, token) in versions[0][..from].iter().enumerate() {
        batch.add(*token, i as i32, &[0], i + 1 == from).ok()?;
    }
    ctx.decode(&mut batch).ok()?;
    let mut scores: Vec<f64> = {
        let first = ctx.get_logits_ith(from as i32 - 1);
        versions.iter().map(|v| log_prob(first, v[from])).collect()
    };
    for seq in 1..versions.len() {
        ctx.copy_kv_cache_seq(0, seq as i32, None, None).ok()?;
    }
    // The endings: each token but a version's last is scored by the one after it.
    let endings: Vec<(usize, usize)> = versions.iter().enumerate().flat_map(|(seq, v)| (from..v.len() - 1).map(move |i| (seq, i))).collect();
    for piece in endings.chunks(SCORING_PIECE as usize) {
        let mut batch = LlamaBatch::new(piece.len(), 1);
        for &(seq, i) in piece {
            batch.add(versions[seq][i], i as i32, &[seq as i32], true).ok()?;
        }
        ctx.decode(&mut batch).ok()?;
        for (row, &(seq, i)) in piece.iter().enumerate() {
            scores[seq] += log_prob(ctx.get_logits_ith(row as i32), versions[seq][i + 1]);
        }
    }
    Some(scores)
}

/// How often an engine's repairs land: (suspects scored, words repaired) by engine file, kept beside the written words.
/// Qwen 3.5 4B scored 268 suspects in two days and repaired none: 4.5 s before each of 137 answers, 610 s in all, for
/// nothing. Cube 2B and 4B repaired 14 of 259 (robot logs, 8-10 Dec). An engine that has scored this many and repaired
/// none reads what was typed, as it was getting anyway, without the wait. A person who types cleanly gets the same.
const TRIES_WITH_NO_REPAIR: usize = 60;

fn engine_record() -> &'static Mutex<HashMap<String, (usize, usize)>> {
    static RECORD: OnceLock<Mutex<HashMap<String, (usize, usize)>>> = OnceLock::new();
    RECORD.get_or_init(|| {
        let mut map = HashMap::new();
        if let Some(text) = engine_record_path().and_then(|p| std::fs::read_to_string(p).ok()) {
            for line in text.lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if let [key, scored, repaired] = parts.as_slice() {
                    if let (Ok(scored), Ok(repaired)) = (scored.parse(), repaired.parse()) {
                        map.insert(key.to_string(), (scored, repaired));
                    }
                }
            }
        }
        Mutex::new(map)
    })
}

fn engine_record_path() -> Option<std::path::PathBuf> {
    written_store().get().map(|p| p.with_file_name("spelling_engines.txt"))
}

fn engine_key(model_path: &str) -> String {
    std::path::Path::new(model_path).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// True once the engine has scored enough suspects and repaired none.
fn repairs_never_land(model_path: &str) -> bool {
    engine_record().lock().is_ok_and(|r| r.get(&engine_key(model_path)).is_some_and(|&(scored, repaired)| scored >= TRIES_WITH_NO_REPAIR && repaired == 0))
}

fn note_tries(model_path: &str, scored: usize, repaired: usize) {
    if scored == 0 {
        return;
    }
    let Ok(mut record) = engine_record().lock() else { return };
    let entry = record.entry(engine_key(model_path)).or_insert((0, 0));
    entry.0 += scored;
    entry.1 += repaired;
    if let Some(path) = engine_record_path() {
        let text: String = record.iter().map(|(k, (s, r))| format!("{k}\t{s}\t{r}\n")).collect();
        let _ = std::fs::write(path, text);
    }
}

pub fn repair_with(backend: &LlamaBackend, model: &LlamaModel, model_path: &str, text: &str, settings: Settings) -> Repair {
    let mut result = Repair { text: text.to_string(), ..Default::default() };
    if text.split_whitespace().count() > MAX_WORDS || text.contains('`') {
        return result;
    }
    let words = words_of(model);
    let found = suspects(text, &words);
    result.suspects = found.len();
    if found.is_empty() {
        return result;
    }
    // More than 4 unknown words in a short message almost always means non-English
    // (Catalan/Spanish) or domain vocabulary split into subwords, not 5+ typos.
    // Skipping prevents 5-15 s pre-message freezes before the first token.
    if found.len() > 4 {
        log::info!(
            "Spelling: skipped ({} unknown words likely non-English/jargon)",
            found.len()
        );
        result.suspects = 0;
        return result;
    }
    if !crate::inference::can_rewind(model) {
        log::debug!("Spelling: skipped on recurrent/hybrid model (multi-seq KV copy unsupported)");
        result.suspects = 0;
        return result;
    }
    if repairs_never_land(model_path) {
        log::info!("Spelling: not read again, this engine's repairs have never landed ({} unknown words left as typed)", found.len());
        result.suspects = 0;
        return result;
    }
    let mut scored = 0usize;
    let started = std::time::Instant::now();
    let Some(mut ctx) = scoring_context(backend, model) else {
        return result;
    };
    log::info!("Spelling: context ready in {} ms", started.elapsed().as_millis());
    // Right to left, so earlier byte offsets stay valid as words change length.
    // Cap at 3 suspects and 450 ms wall-clock budget so pre-message spell-check never stalls chat.
    for suspect in found.iter().rev() {
        if scored >= 3 || started.elapsed().as_millis() >= 450 {
            log::debug!("spelling: hit latency cap ({scored} scored in {} ms)", started.elapsed().as_millis());
            break;
        }
        let options = candidates(&suspect.word, &words, settings.max_candidates);
        if options.is_empty() {
            continue;
        }
        let current = result.text.clone();
        let tokenize = |text: &str| framed_tokens(model, model_path, text);
        let Some(typed) = tokenize(&current) else { continue };
        let versions: Vec<(String, Vec<LlamaToken>, usize)> = options
            .into_iter()
            .filter_map(|(candidate, edits)| {
                let replacement = shaped_like(&candidate, &suspect.word);
                let text = format!("{}{}{}", &current[..suspect.start], replacement, &current[suspect.end..]);
                tokenize(&text).map(|tokens| (replacement, tokens, edits))
            })
            .collect();
        // Score every version, and the message as typed, from the first token
        // any of them changes.
        let from = versions
            .iter()
            .map(|(_, tokens, _)| tokens.iter().zip(&typed).take_while(|(a, b)| a == b).count())
            .min()
            .unwrap_or(0);
        let mut all: Vec<&[LlamaToken]> = vec![&typed];
        all.extend(versions.iter().map(|(_, tokens, _)| tokens.as_slice()));
        // The words after the change, all versions alike, read only as far as `tail`:
        // the rest of the message is the same in every version.
        if settings.tail > 0 {
            let shared_end = all
                .iter()
                .map(|v| v.iter().rev().zip(typed.iter().rev()).take_while(|(a, b)| a == b).count().min(v.len().saturating_sub(from + 1)))
                .min()
                .unwrap_or(0);
            let keep = settings.tail.min(shared_end);
            all = all.into_iter().map(|v| &v[..v.len() - shared_end + keep]).collect();
        }
        let scored_at = std::time::Instant::now();
        let Some(scores) = log_likelihoods(&mut ctx, &all, from) else { continue };
        scored += 1;
        log::debug!(
            "spelling: {} versions, {} tokens read in {} ms",
            all.len(),
            all.iter().map(|v| v.len()).sum::<usize>(),
            scored_at.elapsed().as_millis()
        );
        let as_typed = scores[0];
        let mut best: Option<(f64, String)> = None;
        for ((replacement, _, edits), score) in versions.iter().zip(&scores[1..]) {
            log::debug!("spelling: {:?} -> {replacement:?}: {:+.1} ({edits} edits)", suspect.word, score - as_typed);
            let score = score - settings.per_edit * *edits as f64;
            if best.as_ref().map_or(true, |(s, _)| score > *s) {
                best = Some((score, replacement.clone()));
            }
        }
        if let Some((score, replacement)) = best {
            if score - as_typed > settings.margin {
                result.changes.push((suspect.word.clone(), replacement.clone()));
                result.text = format!("{}{}{}", &current[..suspect.start], replacement, &current[suspect.end..]);
            }
        }
    }
    result.changes.reverse();
    note_tries(model_path, scored, result.changes.len());
    result
}

/// Bench hook (examples/spell_vocab_union): the words of `text` that none of
/// the given vocabularies holds, as the repair would pick them.
#[doc(hidden)]
pub fn suspects_for_bench(text: &str, models: &[&LlamaModel]) -> Vec<String> {
    let mut merged = Words { known: HashSet::new(), known_folded: HashSet::new(), by_len: Vec::new() };
    for model in models {
        let words = words_of(model);
        merged.known.extend(words.known.iter().cloned());
        merged.known_folded.extend(words.known_folded.iter().cloned());
    }
    suspects(text, &merged).into_iter().map(|s| s.word).collect()
}

/// The whole line's log-likelihood and each token's share. For probes.
pub fn likelihood_for_probe(backend: &LlamaBackend, model: &LlamaModel, model_path: &str, text: &str) -> (f64, String) {
    let Some(mut ctx) = scoring_context(backend, model) else {
        return (f64::NAN, String::new());
    };
    let Some(tokens) = framed_tokens(model, model_path, text) else { return (f64::NAN, String::new()) };
    let mut pieces = String::new();
    let mut total = 0.0;
    for end in 2..=tokens.len() {
        let before = if end > 2 { log_likelihoods(&mut ctx, &[&tokens[..end - 1]], 1).map_or(0.0, |s| s[0]) } else { 0.0 };
        let after = log_likelihoods(&mut ctx, &[&tokens[..end]], 1).map_or(0.0, |s| s[0]);
        let piece = model.token_to_str(tokens[end - 1], crate::llm_text::Special::Tokenize).unwrap_or_default();
        pieces.push_str(&format!("{piece:?}{:.1} ", after - if end == 2 { 0.0 } else { before }));
        total = after;
    }
    (total, pieces)
}

pub fn repair(backend: &LlamaBackend, model: &LlamaModel, model_path: &str, text: &str) -> String {
    repair_with(backend, model, model_path, text, Settings::default()).text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    fn vocabulary(list: &[&str]) -> Words {
        let known: HashSet<String> = list.iter().map(|w| w.to_string()).collect();
        let known_folded = known.iter().map(|w| fold(w)).collect();
        Words { known, known_folded, by_len: Vec::new() }
    }

    #[test]
    fn a_spanish_order_with_its_pronoun_is_a_word_and_a_typo_is_not() {
        let words = vocabulary(&["explica", "hacer", "escribe", "deta", "plane"]);
        for word in ["hazme", "explícame", "hacerme", "escríbeme", "dime"] {
            assert!(is_known(word, &words), "{word}");
        }
        for typo in ["detale", "planete", "explicame"] {
            assert!(!is_known(typo, &words), "{typo}");
        }
    }

    #[test]
    fn words_an_engine_wrote_are_known_but_a_typo_it_quoted_back_is_not() {
        let words = vocabulary(&[]);
        assert!(!is_known("fotosíntesisxq", &words));
        remember_words_in("La fotosíntesisxq ocurre en el cloroplastozq. Did you mean «teathzq»?", "que es la fotosintesisxq y teathzq");
        assert!(!is_known("cloroplastozq", &words), "one reply is not enough");
        remember_words_in("El cloroplastozq tiene clorofila.", "y el color?");
        assert!(is_known("cloroplastozq", &words), "two replies are");
        assert!(!is_known("teathzq", &words), "typed by the person in this message");
        assert!(!is_known("fotosintesisxq", &words), "also typed by the person");
    }

    #[test]
    fn distance_counts_a_swap_as_one() {
        assert_eq!(distance(&chars("teh"), &chars("the"), 2), Some(1));
        assert_eq!(distance(&chars("seasns"), &chars("seasons"), 2), Some(1));
        assert_eq!(distance(&chars("cat"), &chars("dogs"), 2), None);
    }

    fn words(list: &[&str]) -> Words {
        let known: HashSet<String> = list.iter().map(|w| w.to_string()).collect();
        let known_folded = known.iter().map(|w| fold(w)).collect();
        let mut by_len: Vec<Vec<(String, Vec<char>)>> = vec![Vec::new(); 20];
        for w in list {
            by_len[w.chars().count()].push((w.to_string(), fold(w).chars().collect()));
        }
        Words { known, known_folded, by_len }
    }

    #[test]
    fn names_codes_and_known_words_are_not_suspects() {
        let w = words(&["how", "many", "does", "have", "the", "and", "canción"]);
        let found: Vec<String> = suspects("How many teath does Menendez have? see x_y and NASA cancion", &w)
            .into_iter()
            .map(|s| s.word)
            .collect();
        assert_eq!(found, vec!["teath", "see"]);
    }

    #[test]
    fn a_capital_at_the_start_of_a_sentence_is_still_checked() {
        let w = words(&["what", "is"]);
        let found: Vec<String> = suspects("Whta is it. Teh end", &w).into_iter().map(|s| s.word).collect();
        assert_eq!(found, vec!["Whta", "Teh", "end"]);
    }

    #[test]
    fn near_words_come_closest_first() {
        let w = words(&["teeth", "teach", "death", "the"]);
        let near: Vec<String> = candidates("teath", &w, 8).into_iter().map(|(c, _)| c).collect();
        assert_eq!(near.len(), 3);
        assert!(!near.contains(&"the".to_string()));
    }
}

#[cfg(test)]
mod p_m173_tests {
    #[test]
    fn the_word_asked_about_is_kept() {
        let text = "com es diu estómac en anglès?";
        let spans = super::asked_about(text);
        let at = text.find("estómac").unwrap();
        assert!(spans.iter().any(|&(a, b)| at >= a && at < b), "{spans:?}");
        let en = "how do you say ventricle in english";
        let at = en.find("ventricle").unwrap();
        assert!(super::asked_about(en).iter().any(|&(a, b)| at >= a && at < b));
        // "english" is not the word asked about.
        let at = en.find("english").unwrap();
        assert!(!super::asked_about(en).iter().any(|&(a, b)| at >= a && at < b));
        assert!(super::asked_about("how many teath does an adult humn have").is_empty());
    }
}

#[cfg(test)]
mod p_m174_tests {
    #[test]
    fn an_engine_whose_repairs_never_land_is_not_read_again() {
        let path = "C:/models/test-engine-p_m174.gguf";
        assert!(!super::repairs_never_land(path));
        super::note_tries(path, 59, 0);
        assert!(!super::repairs_never_land(path));
        super::note_tries(path, 1, 0);
        assert!(super::repairs_never_land(path));
        // One repair keeps it reading.
        let other = "C:/models/test-engine-p_m174-b.gguf";
        super::note_tries(other, 100, 1);
        assert!(!super::repairs_never_land(other));
    }
}
