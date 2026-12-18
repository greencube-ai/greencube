//! A change to a card written in the engine's own words, mapped onto the card.
//!
//! The strict reader in `commands::merge_artifact_update` refused 113 changes in
//! the logs (Oct-Nov 2026, every engine), and the person got the old card back
//! with "I could not make that change stick". Still failing on the newest
//! builds (11-07..11-10): quiz questions written as question + answer with no
//! choices, or options + the answer's text; "add_slide" / "append" for decks
//! (decks had no add at all); rewrites without "type"; several changes glued
//! into one object. The card is known, so code can read all of these. Only used
//! after the strict reader said no, so nothing that worked before changes.

use serde_json::{json, Value};

/// The whole card after the change, or None when it still cannot be read.
pub fn applied(kind: &str, current_json: &str, change: &str) -> Option<String> {
    let mut card: Value = serde_json::from_str(current_json).ok()?;
    let field = field_of(kind)?;
    card.get(field)?.as_array()?;
    let mut changed = false;
    for op in ops_in(change) {
        if apply_one(kind, field, &mut card, &op) {
            changed = true;
        }
    }
    changed.then(|| serde_json::to_string(&card).ok()).flatten()
}

fn field_of(kind: &str) -> Option<&'static str> {
    match kind {
        "quiz" => Some("questions"),
        "flashcards" => Some("cards"),
        "slides" => Some("slides"),
        _ => None,
    }
}

/// Every change object in the text: one, a list of them, or several glued
/// together ('{"op":"replace",...},"op":"replace",...}').
fn ops_in(text: &str) -> Vec<Value> {
    let text = text.trim();
    let mut out = Vec::new();
    let mut stream = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    match stream.next() {
        Some(Ok(Value::Array(list))) => out.extend(list),
        Some(Ok(first)) => {
            out.push(first);
            // Glued: the rest starts with ,"op": — read it as its own object.
            let mut rest = &text[stream.byte_offset()..];
            while let Some(after) = rest.trim_start().strip_prefix(',') {
                let candidate = format!("{{{}", after.trim_start());
                let mut more = serde_json::Deserializer::from_str(&candidate).into_iter::<Value>();
                match more.next() {
                    Some(Ok(value)) if value.get("op").is_some() => {
                        let used = more.byte_offset().saturating_sub(1);
                        out.push(value);
                        rest = &after.trim_start()[used.min(after.trim_start().len())..];
                    }
                    _ => break,
                }
            }
        }
        _ => {}
    }
    out
}

fn text_of(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.get(*k).and_then(|x| x.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
}

fn plain(s: &str) -> String {
    crate::routing::normalize(s)
}

/// The new items an add carries, wherever the engine put them.
fn items_carried(op: &Value) -> Vec<Value> {
    for key in ["items", "slides", "cards", "questions", "flashcards"] {
        if let Some(list) = op.get(key).and_then(|v| v.as_array()) {
            return list.clone();
        }
    }
    for key in ["slide", "item", "card", "question"] {
        if let Some(one) = op.get(key).filter(|v| v.is_object()) {
            return vec![one.clone()];
        }
    }
    if let Some(inner) = op.get("artifact") {
        return items_carried(inner);
    }
    Vec::new()
}

/// The right answers already in a quiz, to offer as wrong choices for a
/// question written with its answer only ("capital of Canada? Ottawa").
fn answer_pool(card: &Value, extra: &[Value]) -> Vec<String> {
    let mut pool: Vec<String> = card
        .get("questions")
        .and_then(|q| q.as_array())
        .map(|qs| {
            qs.iter()
                .filter_map(|q| {
                    let i = q.get("answerIndex")?.as_u64()? as usize;
                    q.get("choices")?.as_array()?.get(i)?.as_str().map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    pool.extend(extra.iter().filter_map(|q| text_of(q, &["answer", "correct", "correct_answer", "correctAnswer", "solution"])));
    pool
}

fn quiz_item(v: &Value, pool: &[String]) -> Option<Value> {
    if v.get("question").is_some() && v.get("choices").is_some() && v.get("answerIndex").is_some() {
        return Some(v.clone());
    }
    let question = text_of(v, &["question", "q", "prompt", "pregunta"])?;
    let mut choices: Vec<String> = match ["choices", "options", "answers", "alternatives", "opciones"].iter().find_map(|k| v.get(*k)) {
        Some(Value::Array(list)) => list.iter().filter_map(|c| c.as_str().map(str::to_string).or_else(|| text_of(c, &["text", "option"]))).collect(),
        Some(Value::Object(map)) => map.values().filter_map(|c| c.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    };
    let answer = ["answerIndex", "correct", "answer", "correct_answer", "correctAnswer", "solution", "respuesta"].iter().find_map(|k| v.get(*k));
    let explanation = text_of(v, &["explanation", "why", "reason", "explicacion"]);
    let mut index = match answer {
        Some(Value::Number(n)) => n.as_u64().map(|n| n as usize).map(|n| if n == choices.len() && n > 0 { n - 1 } else { n }),
        Some(Value::String(s)) => {
            let said = plain(s);
            let letter = (said.len() == 1).then(|| said.chars().next()).flatten().filter(|c| ('a'..='f').contains(c)).map(|c| c as usize - 'a' as usize);
            letter.filter(|i| *i < choices.len()).or_else(|| choices.iter().position(|c| plain(c) == said)).or_else(|| {
                // Only the answer's text: it becomes a choice.
                (choices.is_empty() || !choices.iter().any(|c| plain(c) == said)).then(|| {
                    choices.push(s.trim().to_string());
                    choices.len() - 1
                })
            })
        }
        _ => None,
    }?;
    // Question and answer only: wrong choices from the quiz's other answers.
    if choices.len() < 3 {
        let right = plain(&choices[index]);
        for other in pool {
            if choices.len() >= 4 {
                break;
            }
            if plain(other) != right && !choices.iter().any(|c| plain(c) == plain(other)) {
                choices.push(other.clone());
            }
        }
        if choices.len() < 3 {
            return None;
        }
        // The right one not always first: placed by the question's length.
        let to = question.len() % choices.len();
        choices.swap(index, to);
        index = to;
    }
    (index < choices.len()).then(|| {
        let mut item = json!({ "question": question, "choices": choices, "answerIndex": index });
        if let Some(e) = explanation {
            item["explanation"] = json!(e);
        }
        item
    })
}

fn flashcard(v: &Value) -> Option<Value> {
    let front = text_of(v, &["front", "question", "term", "q", "concept", "word"])?;
    let back = text_of(v, &["back", "answer", "definition", "a", "meaning", "explanation"])?;
    Some(json!({ "front": front, "back": back }))
}

fn slide(v: &Value) -> Option<Value> {
    let title = text_of(v, &["title", "heading", "titulo"])?;
    let mut bullets: Vec<String> = Vec::new();
    for key in ["bullets", "points", "content", "text", "body"] {
        match v.get(key) {
            Some(Value::Array(list)) => {
                bullets.extend(list.iter().filter_map(|b| b.as_str().map(str::to_string).or_else(|| text_of(b, &["text", "content"]))));
            }
            Some(Value::String(s)) => {
                // A paragraph becomes its sentences, at most five.
                bullets.extend(
                    s.split_inclusive(['.', '\n'])
                        .map(|part| part.trim().trim_start_matches(['-', '*', '•']).trim().to_string())
                        .filter(|part| part.len() > 2)
                        .take(5),
                );
            }
            _ => continue,
        }
        if !bullets.is_empty() {
            break;
        }
    }
    let mut out = json!({ "title": title });
    if bullets.is_empty() {
        if let Some(sub) = text_of(v, &["subtitle"]) {
            out["subtitle"] = json!(sub);
            return Some(out);
        }
        return None;
    }
    out["bullets"] = json!(bullets);
    Some(out)
}

fn item_key(kind: &str, v: &Value) -> String {
    plain(&text_of(v, if kind == "slides" { &["title"] } else { &["question", "front"] }).unwrap_or_default())
}

fn shaped(kind: &str, v: &Value, pool: &[String]) -> Option<Value> {
    match kind {
        "quiz" => quiz_item(v, pool),
        "flashcards" => flashcard(v),
        "slides" => slide(v),
        _ => None,
    }
}

fn index_of(op: &Value, len: usize) -> Option<usize> {
    let n = op.get("index").or_else(|| op.get("position")).or_else(|| op.get("number"))?.as_u64()? as usize;
    // One-based as asked ("question 3"); 0 means the first.
    match n {
        0 => (len > 0).then_some(0),
        n if n <= len => Some(n - 1),
        _ => None,
    }
}

fn apply_one(kind: &str, field: &str, card: &mut Value, op: &Value) -> bool {
    let name = op.get("op").and_then(|o| o.as_str()).unwrap_or("add").to_lowercase();
    let carried = items_carried(op);
    let pool = answer_pool(card, &carried);
    let Some(items) = card.get_mut(field).and_then(|f| f.as_array_mut()) else { return false };
    match name.as_str() {
        "add" | "append" | "add_slide" | "add_slides" | "add_item" | "add_items" | "insert" | "push" | "add_question" | "add_questions" | "add_card" | "add_cards" => {
            // The whole card written again under "add" ("Brew Haven on slide 1": 7
            // slides came back and were added to the 7 there, 11-11): it opens on
            // a cover slide, or repeats most of what is there. It replaces the card.
            let new_items: Vec<Value> = carried.iter().filter_map(|v| shaped(kind, v, &pool)).collect();
            let repeated = new_items.iter().filter(|n| items.iter().any(|old| item_key(kind, old) == item_key(kind, n))).count();
            let opens_on_a_cover = kind == "slides" && new_items.first().is_some_and(|f| f.get("bullets").is_none() && f.get("subtitle").is_some());
            if items.len() >= 3 && new_items.len() >= items.len() && (opens_on_a_cover || repeated * 2 >= items.len()) {
                *items = new_items;
                return true;
            }
            let mut added = false;
            for item in carried.iter().filter_map(|v| shaped(kind, v, &pool)) {
                let key = item_key(kind, &item);
                if !key.is_empty() && !items.iter().any(|old| item_key(kind, old) == key) {
                    items.push(item);
                    added = true;
                }
            }
            added
        }
        "replace" | "update" | "edit" | "modify" | "change" => {
            let (Some(at), Some(item)) = (index_of(op, items.len()), carried.first().and_then(|v| shaped(kind, v, &pool))) else { return false };
            items[at] = item;
            true
        }
        "remove" | "delete" => {
            let Some(at) = index_of(op, items.len()).filter(|_| items.len() > 1) else { return false };
            items.remove(at);
            true
        }
        "rewrite" | "replace_all" | "set" | "new" => {
            let new_items: Vec<Value> = carried.iter().filter_map(|v| shaped(kind, v, &pool)).collect();
            if new_items.is_empty() {
                return false;
            }
            *items = new_items;
            if let Some(title) = op.get("artifact").and_then(|a| text_of(a, &["title"])) {
                card["title"] = json!(title);
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIZ: &str = r#"{"type":"quiz","title":"World Capitals Quiz","questions":[
        {"question":"Capital of France?","choices":["Paris","Lyon","Nice","Lille"],"answerIndex":0},
        {"question":"Capital of Japan?","choices":["Osaka","Tokyo","Kyoto","Nara"],"answerIndex":1},
        {"question":"Capital of Italy?","choices":["Milan","Rome","Turin","Naples"],"answerIndex":1}]}"#;

    fn questions(card: &str) -> Vec<Value> {
        serde_json::from_str::<Value>(card).unwrap()["questions"].as_array().unwrap().clone()
    }

    #[test]
    fn quiz_questions_with_the_answer_only_get_choices() {
        // As E2B wrote it, 11-09 (multi-line, question + answer only).
        let change = "{\n  \"op\": \"add\",\n  \"items\": [\n    {\n      \"question\": \"What is the capital of Canada?\",\n      \"answer\": \"Ottawa\"\n    }\n  ]\n}";
        let card = applied("quiz", QUIZ, change).expect("added");
        let qs = questions(&card);
        assert_eq!(qs.len(), 4);
        let new = &qs[3];
        let choices = new["choices"].as_array().unwrap();
        assert!(choices.len() >= 3);
        assert_eq!(choices[new["answerIndex"].as_u64().unwrap() as usize], "Ottawa");
    }

    #[test]
    fn options_and_the_answer_text() {
        let change = r#"{"op":"add","items":[{"question":"Largest ocean?","options":["Atlantic","Pacific","Indian"],"correct_answer":"Pacific"},{"question":"Red planet?","options":["Venus","Mars","Jupiter"],"answer":"b"}]}"#;
        let qs = questions(&applied("quiz", QUIZ, change).unwrap());
        assert_eq!(qs.len(), 5);
        assert_eq!(qs[3]["answerIndex"], 1);
        assert_eq!(qs[4]["answerIndex"], 1);
    }

    #[test]
    fn no_op_means_add_and_glued_replaces_all_apply() {
        let change = r#"{"items":[{"question":"Capital of Spain?","choices":["Madrid","Seville","Bilbao"],"answerIndex":0}]}"#;
        assert_eq!(questions(&applied("quiz", QUIZ, change).unwrap()).len(), 4);
        let glued = r#"{"op":"replace","index":1,"item":{"question":"Capital of Peru?","options":["Lima","Cusco","Arequipa"],"correct":"Lima"}},"op":"replace","index":3,"item":{"question":"Capital of Chile?","options":["Valparaiso","Santiago","Concepcion"],"correct":"Santiago"}}"#;
        let qs = questions(&applied("quiz", QUIZ, glued).unwrap());
        assert_eq!(qs[0]["question"], "Capital of Peru?");
        assert_eq!(qs[2]["question"], "Capital of Chile?");
        assert_eq!(qs[1]["question"], "Capital of Japan?");
    }

    #[test]
    fn decks_get_slides_added_and_rewritten() {
        let deck = r#"{"type":"slides","title":"Rome","slides":[{"title":"Rome","subtitle":"A short history"},{"title":"The Republic","bullets":["Founded 509 BC"]}]}"#;
        let add = r#"{"op":"add_slide","slide":{"title":"The Fall of the Empire","content":"The Western Roman Empire collapsed in 476 AD. Odoacer deposed the last emperor. Many causes."}}"#;
        let out: Value = serde_json::from_str(&applied("slides", deck, add).unwrap()).unwrap();
        let slides = out["slides"].as_array().unwrap();
        assert_eq!(slides.len(), 3);
        assert_eq!(slides[2]["bullets"].as_array().unwrap().len(), 3);
        let append = r#"{"op":"append","artifact":{"title":"Rome","slides":[{"title":"The Republic","content":"dup"},{"title":"Legacy","content":"Roads. Law. Latin."}]}}"#;
        let out: Value = serde_json::from_str(&applied("slides", deck, append).unwrap()).unwrap();
        assert_eq!(out["slides"].as_array().unwrap().len(), 3, "the repeat is not added twice");
        let rewrite = r#"{"op":"rewrite","artifact":{"title":"La Roma antigua","slides":[{"title":"Introducción","content":"Roma fue una civilización."},{"title":"Fin","content":"Cayó en 476."}]}}"#;
        let out: Value = serde_json::from_str(&applied("slides", deck, rewrite).unwrap()).unwrap();
        assert_eq!(out["title"], "La Roma antigua");
        assert_eq!(out["type"], "slides");
        assert_eq!(out["slides"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn the_whole_deck_under_add_replaces_it() {
        let deck = r#"{"type":"slides","title":"Cafe","slides":[{"title":"Cafe","subtitle":"Plan"},{"title":"Menu","bullets":["Coffee"]},{"title":"Prices","bullets":["2 euros"]},{"title":"Team","bullets":["Ana"]}]}"#;
        let again = r#"{"op":"add","items":[{"title":"Brew Haven","subtitle":"Plan"},{"title":"Our menu","bullets":["Coffee","Tea"]},{"title":"What it costs","bullets":["2 euros"]},{"title":"Who we are","bullets":["Ana"]}]}"#;
        let out: Value = serde_json::from_str(&applied("slides", deck, again).unwrap()).unwrap();
        let slides = out["slides"].as_array().unwrap();
        assert_eq!(slides.len(), 4);
        assert_eq!(slides[0]["title"], "Brew Haven");
        // Four new questions for a three-question quiz are added, not swapped in.
        let more = r#"{"op":"add","items":[{"question":"Capital of Peru?","choices":["Lima","Cusco","Puno"],"answerIndex":0},{"question":"Capital of Chile?","choices":["Santiago","Arica","Talca"],"answerIndex":0},{"question":"Capital of Cuba?","choices":["Havana","Holguin","Bayamo"],"answerIndex":0},{"question":"Capital of Iran?","choices":["Tehran","Shiraz","Tabriz"],"answerIndex":0}]}"#;
        assert_eq!(questions(&applied("quiz", QUIZ, more).unwrap()).len(), 7);
    }

    #[test]
    fn what_cannot_be_read_changes_nothing() {
        assert!(applied("quiz", QUIZ, "{}").is_none());
        assert!(applied("quiz", QUIZ, r#"{"op":"dance"}"#).is_none());
        assert!(applied("quiz", QUIZ, r#"{"op":"remove","index":9}"#).is_none());
        assert!(applied("document", r#"{"markdown":"x"}"#, r#"{"op":"add","items":[]}"#).is_none());
    }
}
