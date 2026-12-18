//! Answers to a quiz typed into the chat ("b, c, a", "mercury, saturn, 8",
//! "1-b 2-a 3-c", "q3 venus"), graded by the app from the quiz's own answer key.
//!
//! The robot answered a quiz in the chat and the app said "I replaced the second
//! question in the quiz", or nothing at all (11-07..11-10, both engines). The app
//! holds the key, so it grades exactly and hands the engine the result to say in
//! the person's language. Nothing here depends on the engine or on a language:
//! the answers are matched against the quiz's own choices.

use crate::db::StoredMessage;
use crate::routing::normalize;

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub question: String,
    pub choices: Vec<String>,
    pub answer: usize,
}

/// The quiz on screen: the newest card in the last two replies, when it is a
/// quiz. A newer card of another kind means the quiz is no longer what they mean.
pub fn current_quiz(history: &[StoredMessage]) -> Option<Vec<Question>> {
    for message in history.iter().rev().filter(|m| m.role == "assistant").take(2) {
        if let Some(card) = newest_card(&message.content) {
            return card;
        }
    }
    None
}

/// Some(None): the newest card in this text is not a quiz.
fn newest_card(text: &str) -> Option<Option<Vec<Question>>> {
    const OPEN: &str = "<greencube_artifact>";
    const CLOSE: &str = "</greencube_artifact>";
    let start = text.rfind(OPEN)? + OPEN.len();
    let end = text[start..].find(CLOSE).map(|e| start + e).unwrap_or(text.len());
    let Ok(card) = serde_json::from_str::<serde_json::Value>(text[start..end].trim()) else {
        return Some(None);
    };
    let kind = card.get("type").and_then(|t| t.as_str()).unwrap_or("quiz");
    let Some(items) = card.get("questions").and_then(|q| q.as_array()).filter(|_| kind == "quiz") else {
        return Some(None);
    };
    let questions: Vec<Question> = items
        .iter()
        .filter_map(|q| {
            let choices: Vec<String> = q.get("choices")?.as_array()?.iter().filter_map(|c| c.as_str().map(str::to_string)).collect();
            let answer = q.get("answerIndex")?.as_u64()? as usize;
            (answer < choices.len()).then(|| Question { question: q.get("question").and_then(|t| t.as_str()).unwrap_or("").to_string(), choices, answer })
        })
        .collect();
    Some((!questions.is_empty()).then_some(questions))
}

/// What they picked for one question: a choice, or something that is none of them.
#[derive(Debug, Clone, PartialEq)]
enum Pick {
    Choice(usize),
    Other(String),
}

/// A choice as shown, without a lettered start the engine sometimes writes: "B) Saturn".
fn shown_choice(choice: &str) -> &str {
    let t = choice.trim();
    let mut chars = t.chars();
    match (chars.next(), chars.next(), chars.next()) {
        (Some(l), Some(m), Some(' ')) if ('a'..='f').contains(&l.to_ascii_lowercase()) && matches!(m, ')' | '.' | ':') => t[3..].trim_start(),
        _ => t,
    }
}

/// The same, plain, for matching what they typed.
fn bare_choice(choice: &str) -> String {
    normalize(shown_choice(choice))
}

fn letter_index(word: &str) -> Option<usize> {
    let mut chars = word.chars();
    let c = chars.next()?;
    (chars.next().is_none() && ('a'..='f').contains(&c)).then(|| c as usize - 'a' as usize)
}

fn pick_for(part: &str, question: &Question) -> Pick {
    let said = normalize(part);
    if let Some(i) = letter_index(&said).filter(|i| *i < question.choices.len()) {
        return Pick::Choice(i);
    }
    let words: Vec<&str> = said.split_whitespace().collect();
    let matches: Vec<usize> = question
        .choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| {
            let choice = bare_choice(choice);
            let theirs: Vec<&str> = choice.split_whitespace().collect();
            !choice.is_empty()
                && (choice == said
                    // "saturn" for "Saturn, the ringed planet"; "the 8 planets" for "8".
                    || (!words.is_empty() && theirs.windows(words.len()).any(|w| w == words.as_slice()))
                    || (!theirs.is_empty() && words.windows(theirs.len()).any(|w| w == theirs.as_slice())))
        })
        .map(|(i, _)| i)
        .collect();
    if let [one] = matches.as_slice() {
        return Pick::Choice(*one);
    }
    // A word typed short or in a neighbour language: "fotosintesi" for
    // "fotosíntesis" (five letters in common at the start, one choice like it).
    let stem = |w: &str| w.chars().take(5).collect::<String>();
    let close: Vec<usize> = question
        .choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| {
            let choice = bare_choice(choice);
            words.len() == 1 && words[0].len() >= 5 && choice.split_whitespace().any(|w| w.len() >= 5 && stem(w) == stem(words[0]))
        })
        .map(|(i, _)| i)
        .collect();
    match close.as_slice() {
        [one] => Pick::Choice(*one),
        _ => Pick::Other(part.trim().to_string()),
    }
}

/// "q3", "p2", "3)", "3.", "3-", "3:", "pregunta 3": the question's number and the rest.
fn numbered(part: &str) -> (Option<usize>, &str) {
    let trimmed = part.trim_start();
    let lower = crate::text_safe::lower(&trimmed);
    let mut at = 0;
    for prefix in ["pregunta", "question", "preg", "q", "p"] {
        if lower.starts_with(prefix) && lower[prefix.len()..].trim_start().starts_with(|c: char| c.is_ascii_digit()) {
            at = prefix.len();
            break;
        }
    }
    let rest = trimmed[at..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 2 {
        return (None, part.trim());
    }
    let after = &rest[digits.len()..];
    let marked = after.starts_with(|c: char| matches!(c, ')' | '.' | '-' | ':' | '=')) || at > 0;
    // "8" alone is an answer, not question 8; "3b" is question 3, answer b.
    let glued_letter = after.len() == 1 && letter_index(&after.to_lowercase()).is_some();
    if !marked && !glued_letter {
        return (None, part.trim());
    }
    let answer = after.trim_start_matches(|c: char| matches!(c, ')' | '.' | '-' | ':' | '=')).trim();
    (digits.parse().ok().filter(|n: &usize| *n >= 1), answer)
}

/// The answers in a message, by question index, when the message reads as
/// answers to this quiz and nothing else.
fn answers(quiz: &[Question], message: &str) -> Option<Vec<(usize, Pick)>> {
    // "answers: A, B, B, D...", "mis respuestas: a b c": the label goes. "answers: A" was
    // read as the first answer and marked wrong: 4/8 for a real 5/8 (v153, d12, 11-11).
    let message = without_answer_label(message);
    let message = message.as_str();
    answers_listed(quiz, message)
        .or_else(|| one_letter(quiz, message))
        .or_else(|| letter_run(quiz, message))
        .or_else(|| all_the_same(quiz, message))
        .or_else(|| answers_marked(quiz, message))
        .or_else(|| numbers_in_a_row(quiz, message))
}

/// "B", "la b", "i think c?": one letter and nothing else is their answer to the first question.
/// "quiz me on my bio notes" then "B" got "provide the notes you want me to quiz you on" (fresh
/// set d, m36, 24 Nov): a lone letter was never graded.
fn one_letter(quiz: &[Question], message: &str) -> Option<Vec<(usize, Pick)>> {
    const FILLER: &[&str] = &[
        "la", "el", "the", "answer", "respuesta", "resposta", "i", "think", "creo", "crec", "que", "es", "is", "its", "it", "option", "opcion", "opcio",
        "maybe", "quizas", "igual", "letter", "letra", "lletra", "my", "mi",
    ];
    if message.chars().count() > 30 {
        return None;
    }
    let plain = normalize(message);
    let left: Vec<&str> = plain.split_whitespace().filter(|w| !FILLER.contains(w)).collect();
    let [only] = left.as_slice() else { return None };
    let k = letter_index(only).filter(|k| *k < quiz[0].choices.len())?;
    Some(vec![(0, Pick::Choice(k))])
}

fn without_answer_label(message: &str) -> String {
    let trimmed = message.trim();
    if let Some(colon) = trimmed.find(':').filter(|at| *at <= 30) {
        let label = &trimmed[..colon];
        let words = label.split_whitespace().count();
        if words <= 3 && !label.chars().any(|c| c.is_ascii_digit()) && label.chars().count() > 1 {
            return trimmed[colon + 1..].trim().to_string();
        }
    }
    trimmed.to_string()
}

/// "did i pass?? c a b d a", "A B D C ¿qué tal?", "corrigeme: a b c": a run of
/// lone letters inside a sentence. Three or more lone letters in a row never
/// happen in a sentence otherwise; two count when the quiz has two questions.
fn letter_run(quiz: &[Question], message: &str) -> Option<Vec<(usize, Pick)>> {
    let plain = normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let mut best: &[&str] = &[];
    let mut start = 0;
    for i in 0..=words.len() {
        if i == words.len() || letter_index(words[i]).is_none() {
            if i - start > best.len() {
                best = &words[start..i];
            }
            start = i + 1;
        }
    }
    let fits = best.len() == quiz.len() || (best.len() >= 3 && best.len() <= quiz.len());
    if !fits || best.len() < 2 || message.chars().count() > 120 {
        return None;
    }
    best.iter()
        .enumerate()
        .map(|(i, w)| letter_index(w).filter(|k| *k < quiz[i].choices.len()).map(|k| (i, Pick::Choice(k))))
        .collect()
}

/// "pongo todo a", "all b lol": the same letter for every question.
fn all_the_same(quiz: &[Question], message: &str) -> Option<Vec<(usize, Pick)>> {
    if message.chars().count() > 120 {
        return None;
    }
    let plain = normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let k = words
        .windows(2)
        .find_map(|w| matches!(w[0], "todo" | "todas" | "todos" | "all" | "tot" | "totes" | "tutto" | "tudo").then(|| letter_index(w[1])).flatten())?;
    quiz.iter().enumerate().map(|(i, q)| (k < q.choices.len()).then_some((i, Pick::Choice(k)))).collect()
}

/// "la 1 és la b, la 2 la c i la 3 la d", "la 3 es la de 1789 right?",
/// "is q3 venus?", "primera a segunda c tercera b", "1 b, 2 c, la 3 no la sé":
/// each answer after the question it belongs to. Questions they say they do
/// not know are left out.
fn answers_marked(quiz: &[Question], message: &str) -> Option<Vec<(usize, Pick)>> {
    if message.chars().count() > 160 {
        return None;
    }
    let plain = normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    const BEFORE_NUMBER: &[&str] = &["la", "el", "the", "question", "pregunta", "preg", "q", "p", "number", "num", "numero"];
    const ORDINALS: &[(&str, usize)] = &[
        ("primera", 1), ("primer", 1), ("primero", 1), ("first", 1), ("segunda", 2), ("segundo", 2), ("segona", 2), ("segon", 2), ("second", 2),
        ("tercera", 3), ("tercero", 3), ("tercer", 3), ("third", 3), ("cuarta", 4), ("cuarto", 4), ("quarta", 4), ("quart", 4), ("fourth", 4),
        ("quinta", 5), ("quinto", 5), ("cinquena", 5), ("fifth", 5),
    ];
    // Where each answer starts: a question number in a marked place, or an ordinal.
    let mut marks: Vec<(usize, usize)> = Vec::new(); // (word index, question index)
    for (i, w) in words.iter().enumerate() {
        let glued = w.strip_prefix('q').or_else(|| w.strip_prefix('p')).and_then(|n| n.parse::<usize>().ok());
        let after_answer = marks.last().is_some_and(|m| i > m.0 + 1);
        // "check my answers: 1 d 2 b": a number with a lone letter after it.
        let letter_next = words.get(i + 1).is_some_and(|n| letter_index(n).is_some());
        let number = w.parse::<usize>().ok().filter(|_| i == 0 || BEFORE_NUMBER.contains(&words[i - 1]) || after_answer || letter_next);
        let ordinal = ORDINALS.iter().find(|(o, _)| o == w).map(|(_, n)| *n);
        // "1c", "2a": the number and the letter in one word.
        let number_letter = (w.len() == 2 && letter_index(&w[1..]).is_some()).then(|| w[..1].parse::<usize>().ok()).flatten();
        if let Some(n) = glued.or(ordinal).or(number_letter).or(number).filter(|n| (1..=quiz.len()).contains(n)) {
            marks.push((i, n - 1));
        }
    }
    if marks.is_empty() {
        return None;
    }
    const FILLER: &[&str] = &[
        "es", "is", "era", "was", "la", "el", "the", "de", "creo", "q", "que", "i", "think", "verdad", "right", "oi", "no", "eh", "y", "and", "then",
        "one", "uno", "una", "answer", "respuesta", "resposta", "would", "be", "sera", "seria", "for", "en", "on", "bien", "ok", "lo", "it", "its",
    ];
    const DONT_KNOW: &[&str] = &["no se", "ni idea", "no idea", "no la se", "no lo se", "no ho se", "nose", "idk", "dunno", "pass"];
    let mut out = Vec::new();
    for (k, &(at, q)) in marks.iter().enumerate() {
        let end = marks.get(k + 1).map(|m| m.0).unwrap_or(words.len());
        let span: Vec<&str> = words[at + 1..end].to_vec();
        let mut said: Vec<&str> = span.iter().copied().filter(|w| !FILLER.contains(w)).collect();
        // "1c": the letter is in the mark itself.
        if words[at].len() == 2 && words[at][..1].parse::<usize>().is_ok() && letter_index(&words[at][1..]).is_some() {
            said.insert(0, &words[at][1..]);
        }
        let joined = format!(" {} ", span.join(" "));
        if DONT_KNOW.iter().any(|d| joined.contains(&format!(" {d} "))) || said.is_empty() {
            continue;
        }
        // The answer is the first thing said: "la b", "la de 1789", "venus".
        let first_letter = said.iter().find(|w| letter_index(w).is_some()).copied();
        let pick = match first_letter {
            Some(l) if said.len() <= 2 => pick_for(l, &quiz[q]),
            _ if said.len() <= 3 => pick_for(&said.join(" "), &quiz[q]),
            _ => return None,
        };
        out.push((q, pick));
    }
    let real = out.iter().filter(|(_, p)| matches!(p, Pick::Choice(_))).count();
    (!out.is_empty() && real * 2 >= out.len() + usize::from(out.len() > 1)).then_some(out)
}

/// "8 3 2" for a quiz of numbers, "1 skin 2 4 3 white 4 212": the answers in
/// a row, by position, when every one is one of its question's choices.
fn numbers_in_a_row(quiz: &[Question], message: &str) -> Option<Vec<(usize, Pick)>> {
    if message.chars().count() > 80 {
        return None;
    }
    let plain = normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let all_choices = |pairs: Vec<(usize, &str)>| -> Option<Vec<(usize, Pick)>> {
        pairs
            .into_iter()
            .map(|(i, w)| match pick_for(w, quiz.get(i)?) {
                Pick::Choice(k) => Some((i, Pick::Choice(k))),
                Pick::Other(_) => None,
            })
            .collect()
    };
    if words.len() == quiz.len() {
        if let Some(out) = all_choices(words.iter().enumerate().map(|(i, w)| (i, *w)).collect()) {
            return Some(out);
        }
    }
    // Number, answer, number, answer, in order.
    if words.len() == quiz.len() * 2 && words.iter().step_by(2).enumerate().all(|(i, w)| w.parse::<usize>().ok() == Some(i + 1)) {
        return all_choices(words.iter().skip(1).step_by(2).enumerate().map(|(i, w)| (i, *w)).collect());
    }
    None
}

fn answers_listed(quiz: &[Question], message: &str) -> Option<Vec<(usize, Pick)>> {
    let text = message.trim().trim_end_matches(|c: char| matches!(c, '.' | '!' | '?'));
    if text.is_empty() || text.chars().count() > 200 || quiz.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = text.split(|c: char| matches!(c, ',' | ';' | '\n' | '/' | '|')).map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() == 1 {
        let words: Vec<&str> = parts[0].split_whitespace().collect();
        let compact = normalize(parts[0]);
        if words.len() > 1 && words.iter().all(|w| letter_index(&normalize(w)).is_some() || numbered(w).0.is_some()) {
            // "b c a d" or "1b 2c 3a" or "1) b 2) c".
            parts = words;
        } else if quiz.len() >= 3 && compact.len() == quiz.len() && compact.chars().all(|c| ('a'..='f').contains(&c)) {
            // "bcad"
            return Some(compact.chars().enumerate().map(|(i, c)| (i, Pick::Choice(c as usize - 'a' as usize))).filter(|(i, p)| matches!(p, Pick::Choice(k) if *k < quiz[*i].choices.len())).collect());
        }
    }
    // "1) b 2) c" split into "1)", "b", "2)", "c": join a bare number with what follows.
    let mut joined: Vec<String> = Vec::new();
    for part in parts {
        if let Some(last) = joined.last_mut() {
            if numbered(last).0.is_some() && numbered(last).1.is_empty() {
                last.push(' ');
                last.push_str(part);
                continue;
            }
        }
        joined.push(part.to_string());
    }
    let numbered_parts: Vec<(Option<usize>, String)> = joined.iter().map(|p| { let (n, rest) = numbered(p); (n, rest.to_string()) }).collect();
    // Answers are short: a sentence that happens to name a choice is not one.
    if numbered_parts.iter().any(|(_, said)| said.split_whitespace().count() > 6) {
        return None;
    }
    let all_numbered = numbered_parts.iter().all(|(n, _)| n.is_some());
    let positional = numbered_parts.len() == quiz.len() && numbered_parts.iter().all(|(n, _)| n.is_none());
    if !all_numbered && !positional {
        return None;
    }
    let mut out = Vec::new();
    for (i, (n, said)) in numbered_parts.iter().enumerate() {
        let index = n.map(|n| n - 1).unwrap_or(i);
        let question = quiz.get(index)?;
        if said.is_empty() {
            return None;
        }
        out.push((index, pick_for(said, question)));
    }
    // Mostly real choices, or this is not an answer sheet ("toronto, sydney,
    // ankara" for a capitals quiz matches; "add more, harder, please" does not).
    let real = out.iter().filter(|(_, p)| matches!(p, Pick::Choice(_))).count();
    let enough = if out.len() == 1 { real == 1 } else { real * 2 >= out.len() + 1 };
    enough.then_some(out)
}

/// The grading as a fact for the engine to tell, in the person's language.
/// "idk", "no sé", "ni idea", "pass" said to the quiz on screen: which question that is (the first one not
/// answered in the chat since the quiz came), its answer, and the next question to ask.
fn dont_know(history: &[StoredMessage], quiz: &[Question], message: &str) -> Option<String> {
    let plain = format!(" {} ", normalize(message));
    const IDK: &[&str] = &[
        " idk ", " i dont know ", " i don t know ", " dunno ", " no idea ", " pass ", " skip ", " no se ", " no lo se ", " ni idea ", " nose ", " paso ",
        " no ho se ", " ni idea ", " ni puta idea ", " ns ", " tampoco lo se ", " tampoco ", " no idea either ", " tampoc ",
    ];
    if plain.split_whitespace().count() > 5 || !IDK.iter().any(|w| plain.contains(w)) {
        return None;
    }
    let card_at = history.iter().rposition(|m| m.role == "assistant" && matches!(newest_card(&m.content), Some(Some(_))))?;
    let mut answered: Vec<usize> = Vec::new();
    for m in history[card_at + 1..].iter().filter(|m| m.role == "user") {
        if let Some(picks) = answers(quiz, &m.content) {
            answered.extend(picks.iter().map(|(i, _)| *i));
        }
        if dont_know_said(&m.content) {
            if let Some(next) = (0..quiz.len()).find(|i| !answered.contains(i)) {
                answered.push(next);
            }
        }
    }
    let now = (0..quiz.len()).find(|i| !answered.contains(i))?;
    let q = &quiz[now];
    let correct = shown_choice(&q.choices[q.answer]);
    let then = quiz.get(now + 1).map(|n| {
        let choices: Vec<String> = n.choices.iter().enumerate().map(|(k, c)| format!("{}) {}", (b'A' + k as u8) as char, shown_choice(c))).collect();
        format!(" Then ask question {} exactly as it is: \"{}\" {}", now + 2, n.question, choices.join(" "))
    }).unwrap_or_else(|| " That was the last question: say so and give the score so far.".to_string());
    Some(format!(
        "They don't know question {} (\"{}\"). The answer, from the quiz's key: {correct}. Give it in one line with a short why, no lecture.{then}",
        now + 1,
        q.question.chars().take(120).collect::<String>()
    ))
}

fn dont_know_said(message: &str) -> bool {
    let plain = format!(" {} ", normalize(message));
    plain.split_whitespace().count() <= 5 && [" idk ", " i dont know ", " i don t know ", " dunno ", " no idea ", " pass ", " skip ", " no se ", " no lo se ", " ni idea ", " nose ", " paso ", " no ho se ", " tampoco ", " tampoc "].iter().any(|w| plain.contains(w))
}

pub fn graded(history: &[StoredMessage], message: &str) -> Option<String> {
    // "por qué la respuesta de la 3 es la c?", "explain q2": a question about
    // an answer, for the engine to explain, not an answer sheet.
    const WHY: &[&str] = &[
        "por", "porque", "why", "how", "explain", "explica", "explicame", "pourquoi", "perche", "perque", "como", "what", "xq", "pq", "porq", "porke",
        "perq", "pk", "wdym", "huh",
    ];
    if normalize(message).split_whitespace().next().is_some_and(|w| WHY.contains(&w)) {
        return None;
    }
    let quiz = current_quiz(history)?;
    // "idk" one question at a time: the answer to the first question not answered yet, then the next one.
    // It got "I don't have access to your files... the [...] sections" (hater set X036, Qwen, m57, 1 Dec).
    if let Some(note) = dont_know(history, &quiz, message) {
        return Some(note);
    }
    let picks = answers(&quiz, message)?;
    let right = picks.iter().filter(|(i, p)| *p == Pick::Choice(quiz[*i].answer)).count();
    let mut lines = Vec::new();
    for (i, pick) in &picks {
        let q = &quiz[*i];
        let correct = shown_choice(&q.choices[q.answer]);
        let question: String = q.question.chars().take(90).collect();
        lines.push(match pick {
            Pick::Choice(k) if *k == q.answer => format!("Q{} \"{question}\": {correct}, right", i + 1),
            Pick::Choice(k) => format!("Q{} \"{question}\": they said {}, wrong; the answer is {correct}", i + 1, shown_choice(&q.choices[*k])),
            Pick::Other(said) => format!("Q{} \"{question}\": they said \"{said}\", not one of the choices; the answer is {correct}", i + 1),
        });
    }
    Some(format!(
        "They are answering the quiz. Graded by the app from its answer key (correct, do not regrade): {right} of {} right. {}. The score and right answers are already shown above your reply: give one short line on why for each wrong one. Do not change or rewrite the quiz.",
        picks.len(),
        lines.join("; ")
    ))
}

/// A quiz or flashcard set tidied by code before it is saved (11-11):
/// - letters the engine wrote into the choices ("A. Paris") go: the screen adds its
///   own and showed "A  C. The Third Estate" (c19);
/// - right answers spread over the positions when most sit in one (7 of 10 were A, c18),
///   unless a choice depends on its place ("all of the above") or the explanation names a letter;
/// - placeholder items ("front_14") go.
/// True when anything changed.
pub fn tidy(card: &mut serde_json::Value) -> bool {
    let mut changed = false;
    // "front_14", "back 3", "question2": a name for a field, not content.
    let is_placeholder = |s: &str| {
        let p: String = normalize(s).split_whitespace().collect();
        ["front", "back", "question", "answer", "card", "term", "definition"]
            .iter()
            .any(|k| p.strip_prefix(k).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())))
    };
    if let Some(cards) = card.get_mut("cards").and_then(|c| c.as_array_mut()) {
        let before = cards.len();
        cards.retain(|c| !["front", "back"].iter().any(|k| c.get(*k).and_then(|v| v.as_str()).is_some_and(is_placeholder)));
        changed |= cards.len() != before;
    }
    let Some(questions) = card.get_mut("questions").and_then(|q| q.as_array_mut()) else { return changed };
    // A letter mark, in order or shuffled after a change ("A c) ..." on screen, v152, c17).
    let letter_mark = |c: &str, _i: usize| {
        let t = c.trim_start();
        let mut chars = t.chars();
        let (Some(l), Some(m)) = (chars.next(), chars.next()) else { return None };
        (('a'..='f').contains(&l.to_ascii_lowercase()) && matches!(m, '.' | ')' | ':') && chars.next().is_some_and(char::is_whitespace)).then(|| t[2..].trim_start().to_string())
    };
    for q in questions.iter_mut() {
        let Some(choices) = q.get_mut("choices").and_then(|c| c.as_array_mut()) else { continue };
        let stripped: Option<Vec<String>> = choices.iter().enumerate().map(|(i, c)| letter_mark(c.as_str()?, i)).collect();
        if let Some(stripped) = stripped.filter(|s| s.len() >= 2 && s.iter().all(|x| !x.is_empty())) {
            *choices = stripped.into_iter().map(serde_json::Value::String).collect();
            changed = true;
        }
    }
    // Choices that are bits of the card's own format ("@answerIndex", "answerIndex:1,",
    // "explanation", v153, d12, d14): they go; a question left with under two goes.
    let format_bit = |c: &str| {
        let p: String = c.trim().trim_start_matches('@').to_lowercase().chars().filter(|ch| ch.is_alphanumeric()).collect();
        ["answerindex", "explanation", "choices", "question", "correct", "answer"].iter().any(|k| p == *k || (p.starts_with(k) && p[k.len()..].chars().all(|ch| ch.is_ascii_digit())))
    };
    let before_bits = questions.len();
    questions.retain_mut(|q| {
        let Some(answer) = q.get("answerIndex").and_then(|a| a.as_u64()).map(|a| a as usize) else { return true };
        let Some(choices) = q.get("choices").and_then(|c| c.as_array()).cloned() else { return true };
        if !choices.iter().any(|c| c.as_str().is_some_and(format_bit)) {
            return true;
        }
        if choices.get(answer).and_then(|c| c.as_str()).is_some_and(format_bit) {
            return false;
        }
        let right = choices[answer].clone();
        let kept: Vec<serde_json::Value> = choices.into_iter().filter(|c| !c.as_str().is_some_and(format_bit)).collect();
        if kept.len() < 2 {
            return false;
        }
        let at = kept.iter().position(|c| *c == right).unwrap_or(0);
        q["choices"] = serde_json::Value::Array(kept);
        q["answerIndex"] = serde_json::json!(at);
        true
    });
    changed |= questions.len() != before_bits;
    // Arithmetic the app can do itself: the key set to the one choice that equals it
    // ("5/6 - 1/3" keyed 1/6, "1/2 + 1/3" keyed 2/5, v153, d13, 11-11).
    for q in questions.iter_mut() {
        let Some(text) = q.get("question").and_then(|t| t.as_str()).map(str::to_string) else { continue };
        let Some(value) = crate::quiz_maths::value_asked(&text) else { continue };
        let Some(choices) = q.get("choices").and_then(|c| c.as_array()).cloned() else { continue };
        let matching: Vec<usize> = choices.iter().enumerate().filter(|(_, c)| c.as_str().and_then(crate::quiz_maths::value_of).is_some_and(|v| v == value)).map(|(i, _)| i).collect();
        if let [only] = matching[..] {
            if q.get("answerIndex").and_then(|a| a.as_u64()) != Some(only as u64) {
                q["answerIndex"] = serde_json::json!(only);
                changed = true;
            }
        }
        // Two choices that both equal it ("1/2" and "2/4"): both right, so one goes
        // (todo P1.7: two right choices caught).
        if matching.len() >= 2 && choices.len() - (matching.len() - 1) >= 2 {
            let keep = matching[0];
            let kept: Vec<serde_json::Value> = choices.iter().enumerate().filter(|(i, _)| *i == keep || !matching.contains(i)).map(|(_, c)| c.clone()).collect();
            let at = kept.iter().position(|c| *c == choices[keep]).unwrap_or(0);
            q["choices"] = serde_json::Value::Array(kept);
            q["answerIndex"] = serde_json::json!(at);
            changed = true;
        }
    }
    // The answer written in its own question ("Which gas, carbon dioxide, do plants take
    // in?") gives it away: those words become a blank (todo P1.7). Only a word answer of
    // four letters or more that no other choice shares.
    for q in questions.iter_mut() {
        let Some(answer) = q.get("answerIndex").and_then(|a| a.as_u64()).map(|a| a as usize) else { continue };
        let Some(choices) = q.get("choices").and_then(|c| c.as_array()).cloned() else { continue };
        let Some(text) = q.get("question").and_then(|t| t.as_str()).map(str::to_string) else { continue };
        let Some(right) = choices.get(answer).and_then(|c| c.as_str()).map(|c| c.trim().trim_end_matches('.').to_string()) else { continue };
        let plain_right = normalize(&right);
        if plain_right.chars().filter(|c| c.is_alphabetic()).count() < 4 || plain_right.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        let padded = format!(" {} ", normalize(&text));
        let others_in = choices.iter().enumerate().any(|(i, c)| i != answer && c.as_str().is_some_and(|c| padded.contains(&format!(" {} ", normalize(c)))));
        if !padded.contains(&format!(" {plain_right} ")) || others_in {
            continue;
        }
        // Found in the lowercased text, cut in the original: only safe where lowercasing kept
        // every byte where it was (a Turkish "İ" grows by one), so the cut lands between letters.
        let lower = crate::text_safe::lower(&text);
        let same_bytes = lower.len() == text.len() && right.to_lowercase().len() == right.len();
        let found = text.find(right.as_str()).or_else(|| same_bytes.then(|| lower.find(&right.to_lowercase())).flatten());
        if let Some(at) = found.filter(|&at| text.is_char_boundary(at) && text.is_char_boundary(at + right.len())) {
            let blanked = format!("{}___{}", &text[..at], &text[at + right.len()..]);
            q["question"] = serde_json::Value::String(blanked);
            changed = true;
        }
    }
    // A question asked twice goes; a choice written twice goes (the right one kept).
    let before = questions.len();
    let mut seen: Vec<String> = Vec::new();
    questions.retain(|q| {
        let key = normalize(q.get("question").and_then(|t| t.as_str()).unwrap_or(""));
        if key.is_empty() || seen.contains(&key) {
            return key.is_empty();
        }
        seen.push(key);
        true
    });
    changed |= questions.len() != before;
    for q in questions.iter_mut() {
        let Some(answer) = q.get("answerIndex").and_then(|a| a.as_u64()).map(|a| a as usize) else { continue };
        let Some(choices) = q.get("choices").and_then(|c| c.as_array()).cloned() else { continue };
        let right = choices.get(answer).and_then(|c| c.as_str()).map(normalize);
        let mut kept: Vec<serde_json::Value> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        for c in &choices {
            let k = normalize(c.as_str().unwrap_or(""));
            if keys.contains(&k) {
                continue;
            }
            keys.push(k);
            kept.push(c.clone());
        }
        if kept.len() < choices.len() && kept.len() >= 2 {
            if let Some(at) = right.and_then(|r| keys.iter().position(|k| *k == r)) {
                q["choices"] = serde_json::Value::Array(kept);
                q["answerIndex"] = serde_json::json!(at);
                changed = true;
            }
        }
    }
    // Right answers are NOT moved between positions any more: spreading them on every save
    // reshuffled a whole quiz when one question was changed (v157, d12, 11-11).
    changed
}

/// The score and each right answer, written by the app above the reply. The engine
/// said "4 sur 8" for 3 of 8 (c24) and left a wrong answer uncorrected (c19, 11-11).
/// Symbols and letters only, so it reads the same in every language.
pub fn shown(history: &[StoredMessage], message: &str) -> Option<String> {
    graded(history, message)?;
    let quiz = current_quiz(history)?;
    let picks = answers(&quiz, message)?;
    let right = picks.iter().filter(|(i, p)| *p == Pick::Choice(quiz[*i].answer)).count();
    let mut out = format!("**{right}/{}**", picks.len());
    if right == picks.len() {
        out.push_str(" ✓");
    }
    for (i, pick) in &picks {
        let q = &quiz[*i];
        if *pick == Pick::Choice(q.answer) {
            continue;
        }
        let letter = (b'A' + q.answer as u8) as char;
        out.push_str(&format!("\n- {} ✗ → **{letter}.** {}", i + 1, shown_choice(&q.choices[q.answer])));
    }
    Some(out)
}

/// The app's own score for answers typed in the chat: (right, asked).
pub fn score(history: &[StoredMessage], message: &str) -> Option<(usize, usize)> {
    graded(history, message)?;
    let quiz = current_quiz(history)?;
    let picks = answers(&quiz, message)?;
    Some((picks.iter().filter(|(i, p)| *p == Pick::Choice(quiz[*i].answer)).count(), picks.len()))
}

/// The engine's words without any sentence that gives another score than the app's:
/// it wrote its own list under the app's 4/8 and contradicted it (11-11). "3/8",
/// "3 out of 8", "3 de 8", "3 sur 8", "3 di 8" with the same total and another count
/// go. None when nothing changed.
pub fn without_wrong_scores(reply: &str, right: usize, total: usize) -> Option<String> {
    let wrong_score = |sentence: &str| {
        let spaced: String = sentence.chars().map(|c| if c == '/' { " / ".to_string() } else if c.is_alphanumeric() { c.to_lowercase().to_string() } else { " ".to_string() }).collect();
        let words: Vec<String> = spaced.split_whitespace().map(str::to_string).collect();
        words.windows(3).any(|w| {
            let (Ok(a), Ok(b)) = (w[0].parse::<usize>(), w[2].parse::<usize>()) else { return false };
            ["/", "of", "de", "sur", "di", "sobre", "outof"].contains(&w[1].as_str()) && b == total && a != right && a <= total
        }) || words.windows(4).any(|w| {
            let (Ok(a), Ok(b)) = (w[0].parse::<usize>(), w[3].parse::<usize>()) else { return false };
            w[1] == "out" && w[2] == "of" && b == total && a != right && a <= total
        })
    };
    let mut changed = false;
    let mut out = String::new();
    for line in reply.split_inclusive('\n') {
        let mut kept = String::new();
        for sentence in line.split_inclusive(['.', '!', '?']) {
            if wrong_score(sentence) {
                changed = true;
            } else {
                kept.push_str(sentence);
            }
        }
        out.push_str(&kept);
    }
    changed.then(|| out.trim_end().to_string())
}

/// "how many words does it have now?": counted by the app from the document on
/// screen. Asked in c29, the engine swapped the essay for one new paragraph (11-11).
pub fn words_counted(history: &[StoredMessage], message: &str) -> Option<String> {
    let plain = format!(" {} ", normalize(message));
    // "how many slides now?", "quantes diapos té ara?", "cuántas preguntas hay?": the
    // items counted from the card. "quantes diapos te ara?" got "you never said" (v152, d03).
    const HOW_MANY: &[&str] = &[" how many ", " cuantas ", " cuantos ", " quantes ", " quants ", " combien ", " quantas ", " quantos ", " quante ", " wie viele "];
    if HOW_MANY.iter().any(|h| plain.contains(h)) {
        let item = [
            ("slides", &["slide", "diapo", "transparenc"][..]),
            ("questions", &["question", "pregunta", "preg", "pergunta", "domand"][..]),
            ("cards", &["card", "tarjeta", "targeta", "ficha", "carte", "cartao"][..]),
        ]
        .into_iter()
        .find(|(_, words)| plain.split_whitespace().any(|w| words.iter().any(|x| w.starts_with(x))));
        if let Some((field, _)) = item {
            const OPEN: &str = "<greencube_artifact>";
            for m in history.iter().rev().filter(|m| m.role == "assistant").take(6) {
                let Some(at) = m.content.rfind(OPEN) else { continue };
                let start = at + OPEN.len();
                let Some(end) = m.content[start..].find("</greencube_artifact>").map(|e| start + e) else { continue };
                let Ok(card) = serde_json::from_str::<serde_json::Value>(m.content[start..end].trim()) else { continue };
                if let Some(n) = card.get(field).and_then(|a| a.as_array()).map(|a| a.len()) {
                    return Some(format!("the card on screen has {n} {field} (counted by the app; give this number, do not change the card)."));
                }
            }
        }
    }
    const ASKS: &[&str] = &[" how many words", " word count", " cuantas palabras", " numero de palabras", " quantes paraules", " combien de mots", " quantas palavras", " quante parole", " wie viele worter"];
    if !ASKS.iter().any(|a| plain.contains(a)) {
        return None;
    }
    const OPEN: &str = "<greencube_artifact>";
    for m in history.iter().rev().filter(|m| m.role == "assistant").take(4) {
        let Some(at) = m.content.rfind(OPEN) else { continue };
        let start = at + OPEN.len();
        let end = m.content[start..].find("</greencube_artifact>").map(|e| start + e)?;
        let card: serde_json::Value = serde_json::from_str(m.content[start..end].trim()).ok()?;
        if card.get("type").and_then(|t| t.as_str()) != Some("document") {
            return None;
        }
        let text = card.get("markdown").and_then(|t| t.as_str())?;
        let words = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
        return Some(format!("the document on screen has {words} words (counted by the app; give this number, do not change the document)."));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quizzes_are_tidied() {
        let mut quiz = serde_json::json!({"type":"quiz","questions":[
            {"question":"1?","choices":["A. Paris","B. Lyon","C. Nice"],"answerIndex":0},
            {"question":"2?","choices":["Rome","Milan","Turin"],"answerIndex":0},
            {"question":"3?","choices":["Bern","Basel","Zurich"],"answerIndex":0},
            {"question":"4?","choices":["Oslo","Bergen","All of the above"],"answerIndex":0},
            {"question":"5?","choices":["Lima","Cusco","Puno"],"answerIndex":0}]});
        assert!(tidy(&mut quiz));
        let qs = quiz["questions"].as_array().unwrap();
        assert_eq!(qs[0]["choices"][qs[0]["answerIndex"].as_u64().unwrap() as usize], "Paris");
        assert!(!qs[0]["choices"].as_array().unwrap().iter().any(|c| c.as_str().unwrap().starts_with("A.")));
        for q in qs {
            let right = q["choices"][q["answerIndex"].as_u64().unwrap() as usize].as_str().unwrap();
            assert!(["Paris", "Rome", "Bern", "Oslo", "Lima"].contains(&right), "the right answer stays right");
        }
        let mut shuffled = serde_json::json!({"type":"quiz","questions":[
            {"question":"x?","choices":["c) Rome","a) Paris","b) Lyon"],"answerIndex":1},
            {"question":"x?","choices":["c) Rome","a) Paris","b) Lyon"],"answerIndex":1},
            {"question":"y?","choices":["2","4","4","5"],"answerIndex":1}]});
        assert!(tidy(&mut shuffled));
        let qs2 = shuffled["questions"].as_array().unwrap();
        assert_eq!(qs2.len(), 2, "the repeated question goes");
        assert_eq!(qs2[0]["choices"][1], "Paris");
        assert_eq!(qs2[1]["choices"].as_array().unwrap().len(), 3);
        assert_eq!(qs2[1]["choices"][qs2[1]["answerIndex"].as_u64().unwrap() as usize], "4");
        assert!(qs.iter().skip(1).all(|q| q["answerIndex"] == 0), "answers stay where they were");
        let mut cards = serde_json::json!({"type":"flashcards","cards":[{"front":"H","back":"Hydrogen"},{"front":"front_14","back":"x"}]});
        assert!(tidy(&mut cards));
        assert_eq!(cards["cards"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn labels_format_bits_and_sums() {
        let h = planets();
        assert!(graded(&h, "answers: B, C, B").unwrap().contains("3 of 3 right"));
        assert!(graded(&h, "mis respuestas: b c b").unwrap().contains("3 of 3 right"));
        let mut quiz = serde_json::json!({"type":"quiz","questions":[
            {"question":"Who?","choices":["answerIndex:1,","explanation","Banquo","Macduff"],"answerIndex":2},
            {"question":"¿Cuánto es 5/6 - 1/3?","choices":["1/6","1/2","4/3","2/9"],"answerIndex":0},
            {"question":"What is 12 x 3?","choices":["36","39","33","30"],"answerIndex":1}]});
        assert!(tidy(&mut quiz));
        let qs = quiz["questions"].as_array().unwrap();
        assert_eq!(qs[0]["choices"].as_array().unwrap().len(), 2);
        assert_eq!(qs[0]["choices"][qs[0]["answerIndex"].as_u64().unwrap() as usize], "Banquo");
        assert_eq!(qs[1]["choices"][qs[1]["answerIndex"].as_u64().unwrap() as usize], "1/2");
        assert_eq!(qs[2]["choices"][qs[2]["answerIndex"].as_u64().unwrap() as usize], "36");
    }

    #[test]
    fn the_app_writes_the_score_and_right_answers() {
        let h = planets();
        let s = shown(&h, "venus, saturn, 9").unwrap();
        assert!(s.starts_with("**1/3**"), "{s}");
        assert!(s.contains("1 ✗ → **B.** Mercury") && s.contains("3 ✗ → **B.** 8"), "{s}");
        assert_eq!(shown(&h, "mercury, saturn, 8").unwrap(), "**3/3** ✓");
        assert!(shown(&h, "xq la 2 es la c?").is_none());
    }

    #[test]
    fn words_are_counted_from_the_document() {
        let h = vec![
            StoredMessage { id: 1, role: "user".into(), content: "essay".into() },
            StoredMessage { id: 2, role: "assistant".into(), content: "Here.\n\n<greencube_artifact>{\"type\":\"document\",\"title\":\"T\",\"markdown\":\"# Title\\n\\nOne two three, four.\"}</greencube_artifact>".into() },
        ];
        assert!(words_counted(&h, "cuantas palabras tiene ahora?").unwrap().contains("has 5 words"));
        assert!(words_counted(&h, "make it shorter").is_none());
        let deck = vec![StoredMessage { id: 3, role: "assistant".into(), content: "<greencube_artifact>{\"type\":\"slides\",\"title\":\"R\",\"slides\":[{\"title\":\"a\"},{\"title\":\"b\"}]}</greencube_artifact>".into() }];
        assert!(words_counted(&deck, "quantes diapos te ara?").unwrap().contains("2 slides"));
    }

    fn quiz_message(json: &str) -> Vec<StoredMessage> {
        vec![
            StoredMessage { id: 1, role: "user".into(), content: "quiz me".into() },
            StoredMessage { id: 2, role: "assistant".into(), content: format!("Here you go.\n\n<greencube_artifact>{json}</greencube_artifact>") },
        ]
    }

    fn planets() -> Vec<StoredMessage> {
        quiz_message(r#"{"type":"quiz","title":"Planets","questions":[
            {"question":"Closest planet to the Sun?","choices":["Venus","Mercury","Mars","Earth"],"answerIndex":1},
            {"question":"Which planet has the famous rings?","choices":["Jupiter","Uranus","Saturn","Neptune"],"answerIndex":2},
            {"question":"How many planets are there?","choices":["7","8","9","10"],"answerIndex":1}]}"#)
    }

    #[test]
    fn answers_typed_in_the_chat_are_graded_from_the_key() {
        let h = planets();
        for message in ["mercury, saturn, 8", "b, c, b", "b c b", "bcb", "1b 2c 3b", "1) b 2) c 3) b", "1-mercury 2-saturn 3-8", "Mercury\nSaturn\n8"] {
            let fact = graded(&h, message).unwrap_or_else(|| panic!("not graded: {message}"));
            assert!(fact.contains("3 of 3 right"), "{message}: {fact}");
        }
        let fact = graded(&h, "venus, saturn, 9").unwrap();
        assert!(fact.contains("1 of 3 right") && fact.contains("the answer is Mercury") && fact.contains("the answer is 8"), "{fact}");
        // One answer, by its number.
        assert!(graded(&h, "q2 saturn?").unwrap().contains("1 of 1 right"));
        assert!(graded(&h, "pregunta 1: venus").unwrap().contains("0 of 1 right"));
    }

    #[test]
    fn other_follow_ups_are_not_answers() {
        let h = planets();
        for message in [
            "add 3 more questions",
            "make it harder",
            "why is mercury the closest",
            "explain question 2",
            "thanks!",
            "more pls",
            "translate it to spanish",
            "I have 3 more exams, help",
            "otra mas",
            "can you make a quiz about mars, saturn and jupiter instead",
            "i think its saturn, but why does it have rings like that",
        ] {
            assert!(graded(&h, message).is_none(), "graded by mistake: {message}");
        }
    }

    #[test]
    fn only_the_quiz_on_screen() {
        // A newer card of another kind: the quiz is not what they mean.
        let mut h = planets();
        h.push(StoredMessage { id: 3, role: "user".into(), content: "now flashcards".into() });
        h.push(StoredMessage { id: 4, role: "assistant".into(), content: r#"<greencube_artifact>{"type":"flashcards","title":"x","cards":[{"front":"a","back":"b"}]}</greencube_artifact>"#.into() });
        assert!(graded(&h, "b, c, b").is_none());
        // No quiz at all.
        assert!(graded(&[StoredMessage { id: 1, role: "assistant".into(), content: "hello".into() }], "b, c, b").is_none());
    }

    #[test]
    fn next_after_the_first_numbered_part_is_the_second() {
        let h = vec![
            StoredMessage { id: 1, role: "user".into(), content: "help me study this".into() },
            StoredMessage { id: 2, role: "assistant".into(), content: "Guide.\n\n#### **1. Analysis via Consequentialism**\n* a\n\n#### **2. Analysis via Deontology (Kant)**\n* b\n\n### Strategy".into() },
            StoredMessage { id: 3, role: "user".into(), content: "ok start with the first one".into() },
            StoredMessage { id: 4, role: "assistant".into(), content: "Utilitarianism says...".into() },
        ];
        let fact = item_pointed_at(&h, "ok next").expect("next part");
        assert!(fact.contains("part 2") && fact.contains("Analysis via Deontology (Kant)"), "{fact}");
        let mut h2 = h.clone();
        h2[2].content = "ok explain it simply".into();
        assert!(item_pointed_at(&h2, "ok next").is_none());
    }

    #[test]
    fn go_on_after_a_pointed_question_shows_the_next_one() {
        let mut h = quiz_message(r#"{"type":"quiz","questions":[{"question":"Q one?","choices":["a1","b1"],"answerIndex":0},{"question":"Q two?","choices":["a2","b2"],"answerIndex":1},{"question":"Q three?","choices":["a3","b3"],"answerIndex":0},{"question":"Q four?","choices":["A) a4","B) b4"],"answerIndex":1}]}"#);
        h.push(StoredMessage { id: 3, role: "user".into(), content: "la 3 no la entiendo".into() });
        h.push(StoredMessage { id: 4, role: "assistant".into(), content: "La 3 pregunta por...".into() });
        let shown = next_item_for_them(&h, "ok sigue", ("Pregunta", "Tarjeta")).expect("next item");
        assert!(shown.starts_with("**Pregunta 4.** Q four?"), "{shown}");
        assert!(shown.contains("a) a4") && shown.contains("b) b4") && !shown.contains("answer"), "{shown}");
        assert!(next_item_for_them(&h, "por que la 3 es la a", ("Pregunta", "Tarjeta")).is_none());
        // A drawing card after the quiz does not hide it (E04, m83 Qwen).
        h.push(StoredMessage { id: 5, role: "user".into(), content: "explain that better".into() });
        h.push(StoredMessage { id: 6, role: "assistant".into(), content: "Text.\n\n<greencube_artifact>{\"type\":\"labelled\",\"title\":\"S and D\",\"labels\":[]}</greencube_artifact>".into() });
        assert!(card_with_items(&h).is_some_and(|c| c.get("questions").is_some()));
    }

    #[test]
    fn lettered_choices_and_untyped_cards() {
        let h = quiz_message(r#"{"questions":[{"question":"Capital of Canada?","choices":["A) Toronto","B) Ottawa","C) Montreal"],"answerIndex":1},{"question":"Capital of Australia?","choices":["A) Sydney","B) Canberra","C) Perth"],"answerIndex":1},{"question":"Capital of Turkey?","choices":["A) Istanbul","B) Ankara","C) Izmir"],"answerIndex":1}]}"#);
        let fact = graded(&h, "toronto, sydney, ankara").expect("graded");
        assert!(fact.contains("1 of 3 right") && fact.contains("the answer is Ottawa") && fact.contains("the answer is Canberra"), "{fact}");
        assert!(graded(&h, "b b b").unwrap().contains("3 of 3 right"));
    }
}

/// The item of the card on screen a message points at by number ("explain question
/// 2", "por qué la 3 es la c", "what's on slide 4", "la tarjeta 5"), as a fact for
/// the engine: it explained "question 2" from a question that was not in the quiz
/// (blind conversations, Bloc 2, 11-11).
pub fn item_pointed_at(history: &[StoredMessage], message: &str) -> Option<String> {
    let plain = normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    if let Some(fact) = just_answered(history, &words) {
        return Some(fact);
    }
    if let Some(fact) = paragraph_pointed_at(history, message, &words) {
        return Some(fact);
    }
    if goes_to_next(&words) {
        if let Some(fact) = next_listed_part(history) {
            return Some(fact);
        }
    }
    let n: usize = match number_pointed(&words) {
        Some(n) => n,
        // "ok sigue" right after "la 3 no la entiendo": question 4 (enemy set E02, m76-m78 Qwen wrote a second quiz).
        None if goes_to_next(&words) => next_after_pointed(history)?,
        None => return None,
    };
    if n == 0 || n > 40 {
        return None;
    }
    let card = card_with_items(history)?;
    let at = n - 1;
    if let Some(q) = card.get("questions").and_then(|q| q.as_array()).and_then(|qs| qs.get(at)) {
        let choices: Vec<String> = q.get("choices")?.as_array()?.iter().filter_map(|c| c.as_str().map(str::to_string)).collect();
        let answer = q.get("answerIndex").and_then(|a| a.as_u64()).and_then(|a| choices.get(a as usize).cloned()).unwrap_or_default();
        let letters = ["a", "b", "c", "d", "e", "f"];
        let listed: Vec<String> = choices.iter().enumerate().map(|(i, c)| format!("{}) {c}", letters.get(i).unwrap_or(&"?"))).collect();
        return Some(format!(
            "Question {n} of the quiz on screen (use exactly this one): \"{}\" Choices: {}. The quiz's answer: {answer}.",
            q.get("question")?.as_str()?, listed.join("; ")
        ));
    }
    if let Some(s) = card.get("slides").and_then(|s| s.as_array()).and_then(|s| s.get(at)) {
        let bullets: Vec<&str> = s.get("bullets").and_then(|b| b.as_array()).map(|b| b.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
        return Some(format!("Slide {n} of the deck on screen (use exactly this one): \"{}\": {}.", s.get("title")?.as_str()?, bullets.join(" | ")));
    }
    if let Some(c) = card.get("cards").and_then(|c| c.as_array()).and_then(|c| c.get(at)) {
        return Some(format!("Card {n} of the set on screen (use exactly this one): front \"{}\", back \"{}\".", c.get("front")?.as_str()?, c.get("back")?.as_str()?));
    }
    None
}

/// "why was that wrong?", "¿por qué?", "explain it": a short question right after they answered
/// the quiz in the chat means the question they answered. With no number in it the engine asked
/// "what is 'that'?" (fresh set d, m36, 24 Nov).
/// "is the 3rd paragraph a rebuttal?", "que dice el segundo parrafo": that paragraph of the document on screen, from the
/// card (long-chat set L03, m81 Cube 2B asked for the text). Questions only, never an edit.
fn paragraph_pointed_at(history: &[StoredMessage], message: &str, words: &[&str]) -> Option<String> {
    const PARAGRAPH: &[&str] = &["paragraph", "para", "parrafo", "paragraf", "paragrafo", "paragraphe"];
    const ORDINAL: &[(&str, usize)] = &[
        ("first", 1), ("1st", 1), ("second", 2), ("2nd", 2), ("third", 3), ("3rd", 3), ("fourth", 4), ("4th", 4), ("fifth", 5), ("5th", 5),
        ("sixth", 6), ("6th", 6), ("last", 0), ("primer", 1), ("primero", 1), ("segundo", 2), ("segon", 2), ("tercer", 3), ("tercero", 3),
        ("cuarto", 4), ("quart", 4), ("quinto", 5), ("cinque", 5), ("sexto", 6), ("sise", 6), ("ultimo", 0), ("darrer", 0), ("ultim", 0),
    ];
    const EDIT: &[&str] = &[
        "make", "change", "rewrite", "add", "remove", "delete", "replace", "turn", "shorten", "expand", "haz", "cambia", "reescribe", "anade",
        "quita", "borra", "pon", "fes", "canvia", "afegeix", "treu", "escriu", "write",
    ];
    const ASKS: &[&str] = &["is", "does", "what", "whats", "why", "how", "do", "que", "q", "es", "por", "como", "com", "quin", "quina", "explain", "explica", "explicame", "ok", "so", "vale", "pero", "but"];
    let at = words.iter().position(|w| PARAGRAPH.contains(w))?;
    let asks = message.contains('?') || words.first().is_some_and(|w| ASKS.contains(w));
    if !asks || words.iter().any(|w| EDIT.contains(w)) {
        return None;
    }
    let ordinal = |w: &str| ORDINAL.iter().find(|(o, _)| *o == w).map(|(_, n)| *n);
    let n = at
        .checked_sub(1)
        .and_then(|i| ordinal(words[i]))
        .or_else(|| words.get(at + 1).and_then(|w| w.parse::<usize>().ok().or_else(|| ordinal(*w))))?;
    let card = history.iter().rev().filter(|m| m.role == "assistant").take(6).find_map(|m| {
        let start = m.content.rfind("<greencube_artifact>")? + "<greencube_artifact>".len();
        let end = m.content[start..].find("</greencube_artifact>").map(|e| start + e).unwrap_or(m.content.len());
        serde_json::from_str::<serde_json::Value>(m.content[start..end].trim()).ok()
    })?;
    let text = card.get("markdown").or_else(|| card.get("content")).and_then(|t| t.as_str())?;
    // Body paragraphs: not a heading, not a lone bold label ("**Rebuttal:**").
    let body: Vec<&str> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty() && !p.starts_with('#') && !(p.starts_with("**") && p.ends_with("**") && p.split_whitespace().count() <= 8))
        .collect();
    let pick = if n == 0 { body.last()? } else { body.get(n - 1)? };
    let quoted: String = pick.chars().take(900).collect();
    Some(format!("Paragraph {} of the document on screen, as it stands now: \"{quoted}\"", if n == 0 { body.len() } else { n }))
}

/// The quiz played in the chat: the number of the last card question an answer after the card quoted (E04, m81 Cube 4B).
fn last_question_quoted(history: &[StoredMessage]) -> Option<usize> {
    let at = history.iter().enumerate().rev().filter(|(_, m)| m.role == "assistant").take(4).find(|(_, m)| m.content.contains("\"type\":\"quiz\""))?.0;
    let content = &history[at].content;
    let start = content.rfind("<greencube_artifact>")? + "<greencube_artifact>".len();
    let end = content[start..].find("</greencube_artifact>").map(|e| start + e).unwrap_or(content.len());
    let card: serde_json::Value = serde_json::from_str(content[start..end].trim()).ok()?;
    let keys: Vec<String> = card.get("questions")?.as_array()?.iter()
        .map(|q| normalize(q.get("question").and_then(|t| t.as_str()).unwrap_or("")).chars().take(48).collect::<String>())
        .collect();
    history[at + 1..].iter().rev().filter(|m| m.role == "assistant").find_map(|m| {
        let said = normalize(&m.content);
        keys.iter().rposition(|k| k.len() >= 4 && said.contains(k.as_str())).map(|i| i + 1)
    })
}

/// The item number a message names: "la 3", "question 2", "q4", "p2".
fn number_pointed(words: &[&str]) -> Option<usize> {
    const MARK: &[&str] = &["question", "pregunta", "preg", "q", "p", "la", "el", "slide", "diapositiva", "diapo", "card", "tarjeta", "targeta", "number", "numero", "num"];
    words.iter().enumerate().find_map(|(i, w)| {
        let glued = w.strip_prefix('q').or_else(|| w.strip_prefix('p')).and_then(|d| d.parse::<usize>().ok());
        let after_mark = (i > 0 && MARK.contains(&words[i - 1])).then(|| w.parse::<usize>().ok()).flatten();
        glued.or(after_mark)
    })
}

/// A message that only says to go on: "ok sigue", "next one", "la siguiente", "continua".
/// "start with the first one", then "ok next": part k+1 of the numbered parts of the last text reply before that ask
/// ("1. Analysis via Consequentialism", "2. Analysis via Deontology (Kant)"). Only an ordinal word points (a digit
/// points at a card's item), and only a reply without a card.
fn next_listed_part(history: &[StoredMessage]) -> Option<String> {
    const ORDINAL: &[(&str, usize)] = &[
        ("first", 1), ("1st", 1), ("second", 2), ("2nd", 2), ("third", 3), ("3rd", 3), ("fourth", 4), ("4th", 4),
        ("primera", 1), ("primero", 1), ("primer", 1), ("segunda", 2), ("segundo", 2), ("tercera", 3), ("tercero", 3), ("cuarta", 4), ("cuarto", 4),
        ("segona", 2), ("segon", 2), ("tercera", 3), ("quarta", 4),
    ];
    let last_user = history.iter().rposition(|m| m.role == "user")?;
    if history[last_user + 1..].iter().filter(|m| m.role == "assistant").count() > 1 {
        return None;
    }
    let asked = normalize(&history[last_user].content);
    let k = asked.split_whitespace().take(10).find_map(|w| ORDINAL.iter().find(|(o, _)| *o == w).map(|(_, n)| *n))?;
    let listed = history[..last_user].iter().rev().filter(|m| m.role == "assistant").take(2).find(|m| !m.content.contains("<greencube_artifact>"))?;
    // Numbered parts: "#### **2. Analysis via Deontology (Kant)**", "2. Kant", "**2) Kant**".
    let parts: Vec<(usize, String)> = listed.content.lines().filter_map(|line| {
        let t = line.trim().trim_start_matches('#').trim().trim_start_matches("**").trim();
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        let n: usize = digits.parse().ok()?;
        let rest = t[digits.len()..].strip_prefix('.').or_else(|| t[digits.len()..].strip_prefix(')'))?;
        let title = rest.trim().trim_end_matches("**").trim().trim_end_matches(':').trim();
        (!title.is_empty() && title.chars().count() <= 90).then(|| (n, title.to_string()))
    }).collect();
    // A list of parts, numbered in order from 1, at least two of them.
    if parts.len() < 2 || parts.iter().enumerate().any(|(i, (n, _))| *n != i + 1) {
        return None;
    }
    let (n, title) = parts.get(k)?;
    Some(format!("\"Next\" means part {n} of your earlier list: \"{title}\". Go on with that part."))
}

/// The item after the one the last message pointed at ("la 3 no la entiendo", then "ok sigue": 4), or after the last
/// question the chat quoted. None when more than one answer came since.
fn next_after_pointed(history: &[StoredMessage]) -> Option<usize> {
    let last_user = history.iter().rposition(|m| m.role == "user")?;
    if history[last_user + 1..].iter().filter(|m| m.role == "assistant").count() > 1 {
        return None;
    }
    let before = normalize(&history[last_user].content);
    match number_pointed(&before.split_whitespace().collect::<Vec<_>>()) {
        Some(k) => Some(k + 1),
        None => Some(last_question_quoted(history)? + 1),
    }
}

/// "ok sigue" under a quiz or flashcards, written for the person: question n+1 with its choices (never its answer), or
/// card n+1's front. For when the engine wrote the whole set again instead (enemy E02, m83 Qwen). `labels` are the
/// words for "Question" and "Card" in their language.
pub fn next_item_for_them(history: &[StoredMessage], message: &str, labels: (&str, &str)) -> Option<String> {
    let plain = normalize(message);
    if !goes_to_next(&plain.split_whitespace().collect::<Vec<_>>()) {
        return None;
    }
    let n = next_after_pointed(history)?;
    let card = card_with_items(history)?;
    let at = n.checked_sub(1)?;
    if let Some(q) = card.get("questions").and_then(|q| q.as_array()).and_then(|qs| qs.get(at)) {
        let letters = ["a", "b", "c", "d", "e", "f"];
        let choices: Vec<String> = q.get("choices")?.as_array()?.iter().filter_map(|c| c.as_str()).enumerate()
            .map(|(i, c)| format!("{}) {}", letters.get(i).unwrap_or(&"?"), shown_choice(c))).collect();
        return Some(format!("**{} {n}.** {}\n\n{}", labels.0, q.get("question")?.as_str()?.trim(), choices.join("\n")));
    }
    if let Some(c) = card.get("cards").and_then(|c| c.as_array()).and_then(|c| c.get(at)) {
        return Some(format!("**{} {n}.** {}", labels.1, c.get("front")?.as_str()?.trim()));
    }
    None
}

/// The newest quiz, flashcards or deck among the last 6 replies (every card in each), skipping drawings and documents
/// in between: "ok next one" under a quiz found the supply-and-demand drawing and gave up (enemy E04, m83 Qwen).
pub(crate) fn card_with_items(history: &[StoredMessage]) -> Option<serde_json::Value> {
    history.iter().rev().filter(|m| m.role == "assistant").take(6).find_map(|m| {
        m.content.split("<greencube_artifact>").skip(1).collect::<Vec<_>>().into_iter().rev().find_map(|piece| {
            let json = piece.split("</greencube_artifact>").next().unwrap_or(piece).trim();
            let card = serde_json::from_str::<serde_json::Value>(json).ok()?;
            ["questions", "cards", "slides"].iter().any(|k| card.get(*k).is_some_and(|v| v.is_array())).then_some(card)
        })
    })
}

fn goes_to_next(words: &[&str]) -> bool {
    const GO: &[&str] = &["continue", "continua", "continuar", "sigue", "seguir", "segueix", "next", "siguiente", "seguent", "go", "keep", "proceed", "endavant", "adelante"];
    const FILL: &[&str] = &["on", "going", "please", "pls", "porfa", "ok", "okay", "vale", "and", "y", "i", "then", "one", "la", "el", "the", "con", "with", "amb", "now", "ahora", "ara", "so", "pues", "doncs"];
    !words.is_empty() && words.len() <= 5 && words.iter().any(|w| GO.contains(w)) && words.iter().all(|w| GO.contains(w) || FILL.contains(w))
}

fn just_answered(history: &[StoredMessage], words: &[&str]) -> Option<String> {
    const POINTS: &[&str] = &[
        "that", "it", "this", "eso", "esa", "esta", "esto", "aixo", "aquesta", "why", "por", "porque", "perque", "pq", "xq", "explain", "explica", "explicame",
        "wrong", "right", "mal", "bien", "be", "correct", "correcta", "incorrecta",
    ];
    if words.is_empty() || words.len() > 8 || !words.iter().any(|w| POINTS.contains(w)) || words.iter().any(|w| w.chars().any(|c| c.is_ascii_digit())) {
        return None;
    }
    let last_user = history.iter().rposition(|m| m.role == "user")?;
    // Only the reply to that answer may sit between it and now.
    if history[last_user + 1..].iter().filter(|m| m.role == "assistant").count() > 1 {
        return None;
    }
    let quiz = current_quiz(&history[..last_user])?;
    let said = &history[last_user].content;
    let picks = answers(&quiz, &without_answer_label(said))?;
    let lines: Vec<String> = picks
        .iter()
        .map(|(i, pick)| {
            let q = &quiz[*i];
            let correct = shown_choice(&q.choices[q.answer]);
            let theirs = match pick {
                Pick::Choice(k) if *k == q.answer => format!("they said {correct}, which is RIGHT"),
                Pick::Choice(k) => format!("they said {}, which is wrong", shown_choice(&q.choices[*k])),
                Pick::Other(text) => format!("they said \"{text}\", which is wrong"),
            };
            format!("question {} \"{}\": {theirs}; the quiz's answer is {correct}", i + 1, q.question)
        })
        .collect();
    Some(format!("They mean the answer they just gave, from the quiz's key (correct, do not regrade): {}.", lines.join("; ")))
}

#[cfg(test)]
mod item_tests {
    use super::*;

    #[test]
    fn the_item_a_message_points_at() {
        let h = vec![
            StoredMessage { id: 1, role: "user".into(), content: "quiz".into() },
            StoredMessage { id: 2, role: "assistant".into(), content: r#"<greencube_artifact>{"type":"quiz","title":"T","questions":[{"question":"Q one?","choices":["x","y"],"answerIndex":0},{"question":"Q two?","choices":["p","q","r"],"answerIndex":2}]}</greencube_artifact>"#.into() },
        ];
        let fact = item_pointed_at(&h, "explain question 2").unwrap();
        assert!(fact.contains("Q two?") && fact.contains("c) r") && fact.contains("answer: r"), "{fact}");
        assert!(item_pointed_at(&h, "por qué la 2 es la c?").is_some());
        assert!(item_pointed_at(&h, "q1?").unwrap().contains("Q one?"));
        assert!(item_pointed_at(&h, "explain question 9").is_none());
        assert!(item_pointed_at(&h, "I have 3 exams").is_none());
        let essay = vec![
            StoredMessage { id: 1, role: "user".into(), content: "write it".into() },
            StoredMessage { id: 2, role: "assistant".into(), content: format!("<greencube_artifact>{}</greencube_artifact>", serde_json::json!({"type": "document", "title": "T", "markdown": "# T\n\n**Why walk?**\n\nOne.\n\n**Counterpoint:**\n\nTwo about shops.\n\nThree, the answer."})) },
            StoredMessage { id: 3, role: "user".into(), content: "difference between x and y".into() },
            StoredMessage { id: 4, role: "assistant".into(), content: "X is...".into() },
        ];
        let third = item_pointed_at(&essay, "so is the 3rd paragraph an answer to it?").expect("the third paragraph");
        assert!(third.contains("Three, the answer."), "{third}");
        assert!(item_pointed_at(&essay, "que dice el segundo parrafo").unwrap().contains("Two about shops."));
        assert!(item_pointed_at(&essay, "is the last paragraph strong enough?").unwrap().contains("Three, the answer."));
        assert!(item_pointed_at(&essay, "make the second paragraph about air").is_none(), "an edit is not a question");
        assert!(item_pointed_at(&essay, "how long should a paragraph be?").is_none(), "no paragraph named");
        let mut explained = h.clone();
        explained.push(StoredMessage { id: 3, role: "user".into(), content: "la 1 no la entiendo".into() });
        explained.push(StoredMessage { id: 4, role: "assistant".into(), content: "La pregunta 1 trata de...".into() });
        assert!(item_pointed_at(&explained, "ok sigue").unwrap().contains("Q two?"));
        assert!(item_pointed_at(&explained, "next one").unwrap().contains("Q two?"));
        assert!(item_pointed_at(&explained, "ok sigue con el resumen").is_none(), "more than going on");
        assert!(item_pointed_at(&h, "ok sigue").is_none(), "no item pointed at before");
        let mut played = h.clone();
        played.push(StoredMessage { id: 3, role: "user".into(), content: "idk".into() });
        played.push(StoredMessage { id: 4, role: "assistant".into(), content: "It is x.\n\nQ one? A) x B) y".into() });
        played.push(StoredMessage { id: 5, role: "user".into(), content: "explain that better".into() });
        played.push(StoredMessage { id: 6, role: "assistant".into(), content: "Because x is...".into() });
        assert!(item_pointed_at(&played, "ok next one").unwrap().contains("Q two?"), "the question after the one the chat asked");
        let mut past_the_end = explained.clone();
        past_the_end.push(StoredMessage { id: 5, role: "user".into(), content: "la 2".into() });
        past_the_end.push(StoredMessage { id: 6, role: "assistant".into(), content: "La 2 es...".into() });
        assert!(item_pointed_at(&past_the_end, "ok sigue").is_none(), "no third question");
        // A letter alone answers question 1; "why was that wrong?" then means that one.
        assert!(graded(&h, "B").unwrap().contains("they said y, wrong"));
        assert!(graded(&h, "la a").unwrap().contains("1 of 1 right"));
        assert!(graded(&h, "a").is_some());
        assert!(graded(&h, "a lot").is_none());
        assert!(graded(&h, "b thanks").is_none());
        let mut after = h.clone();
        after.push(StoredMessage { id: 3, role: "user".into(), content: "B".into() });
        after.push(StoredMessage { id: 4, role: "assistant".into(), content: "Not quite.".into() });
        let fact = item_pointed_at(&after, "why was that wrong?").unwrap();
        assert!(fact.contains("Q one?") && fact.contains("they said y, which is wrong") && fact.contains("answer is x"), "{fact}");
        let mut right = h.clone();
        right.push(StoredMessage { id: 3, role: "user".into(), content: "a".into() });
        right.push(StoredMessage { id: 4, role: "assistant".into(), content: "Wrong!".into() });
        assert!(item_pointed_at(&right, "why was that wrong?").unwrap().contains("RIGHT"));
        assert!(item_pointed_at(&after, "make me a new quiz about cells").is_none());
    }
}

#[cfg(test)]
mod score_tests {
    #[test]
    fn another_score_from_the_engine_is_left_out() {
        let reply = "You got 4 out of 8 right. Question 2 was tricky. Overall 4/8 is a good start!";
        let clean = super::without_wrong_scores(reply, 3, 8).expect("changed");
        assert!(!clean.contains("4 out of 8") && !clean.contains("4/8"), "{clean}");
        assert!(clean.contains("Question 2 was tricky."));
        assert_eq!(super::without_wrong_scores("Has acertado 3 de 8. Bien hecho.", 3, 8), None, "the same score stays");
        assert!(super::without_wrong_scores("Tienes 5 de 8.", 3, 8).is_some());
        assert_eq!(super::without_wrong_scores("In 1914, 2 of the 8 great powers...", 3, 9), None, "another total is not a score");
    }

    #[test]
    fn the_answer_written_in_its_question_is_blanked() {
        let mut card = serde_json::json!({"type":"quiz","questions":[
            {"question":"Which gas, carbon dioxide, do plants take in?","choices":["Oxygen","Carbon dioxide","Nitrogen","Helium"],"answerIndex":1},
            {"question":"What is the capital of France?","choices":["Paris","Lyon","Nice","Lille"],"answerIndex":0}]});
        assert!(super::tidy(&mut card));
        assert_eq!(card["questions"][0]["question"], "Which gas, ___, do plants take in?");
        assert_eq!(card["questions"][1]["question"], "What is the capital of France?");
        // Letters that grow when lowercased never make the cut land inside a letter.
        let mut turkish = serde_json::json!({"type":"quiz","questions":[{"question":"İSTANBUL hangi ülkede, Türkiye mi?","choices":["Yunanistan","Türkiye"],"answerIndex":1}]});
        super::tidy(&mut turkish);
        assert!(turkish["questions"][0]["question"].as_str().is_some());
    }

    #[test]
    fn two_choices_equal_to_the_answer_leave_one() {
        let mut card = serde_json::json!({"type":"quiz","questions":[{"question":"What is 1/4 + 1/4?","choices":["1/2","2/4","1/8","2/8"],"answerIndex":0}]});
        super::tidy(&mut card);
        let choices = card["questions"][0]["choices"].as_array().unwrap();
        assert_eq!(choices.len(), 3, "{choices:?}");
        assert_eq!(card["questions"][0]["answerIndex"], 0);
    }
}
