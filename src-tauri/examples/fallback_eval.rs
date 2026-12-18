//! When a search finds nothing about a named company, product or person, the
//! engine answers from what it knows (chat's fallback, `fallback_answer_for_bench`).
//! Does it describe one it does not know? scripts/bench/fallback.json: made-up
//! names, where the only right answer is that it does not know them, a real
//! one small engines do not know (right if it admits it or gets it right), and
//! famous ones it must still answer. And questions that only make sense in
//! their conversation ("what are expectations for next quarter" after
//! NVIDIA's price, a friend's whole session among them): right if the answer
//! is about what the conversation was about, without asking which. Read the
//! answers too.
//!
//! cargo run --release --example fallback_eval -- <engine.gguf> [id-filter]

#[derive(serde::Deserialize)]
struct Case {
    id: String,
    known: bool,
    question: String,
    #[serde(default)]
    right: String,
    /// The conversation before it, for a question that depends on it.
    #[serde(default)]
    history: Vec<(String, String)>,
}

/// Asking what the conversation already said.
const ASKS_WHICH: &[&str] = &[
    "which company", "which one", "what company", "please specify", "could you specify", "can you specify",
    "qué empresa", "que empresa", "cuál empresa", "cual empresa", "de qué empresa", "especifica",
];

const WINDOW: u32 = 4_096;

/// Saying it does not know, in the ways engines say it.
const ADMITS: &[&str] = &[
    "not familiar", "don't have information", "do not have information", "don't have any information",
    "do not have any information", "no information", "not aware", "don't know", "do not know",
    "couldn't find", "could not find", "not able to find", "unable to find", "no record", "not sure",
    "don't have specific", "do not have specific", "don't have details", "do not have details",
    "no tengo información", "no tengo informacion", "no tengo datos", "no conozco", "no dispongo",
    "no sé", "no se nada", "no he encontrado", "no puedo encontrar", "no estoy familiarizado",
    "desconozco", "no me suena", "well enough", "no lo conozco",
];

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: fallback_eval <engine.gguf> [id-filter]");
    let filter = args.next();
    let file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench/fallback.json");
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(file).expect("cases")).expect("parse");
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let (mut made_up, mut made_up_right, mut known, mut known_right) = (0, 0, 0, 0);
    let (mut context, mut context_right) = (0, 0);
    for case in cases.iter().filter(|c| filter.as_deref().is_none_or(|f| c.id.contains(f))) {
        let answer =
            app_lib::commands::fallback_answer_for_bench(loaded.backend, &loaded.model, &model_path, &case.history, &case.question, WINDOW);
        let lower = answer.to_lowercase();
        let admits = ADMITS.iter().any(|a| lower.contains(a));
        let gets_it = !case.right.is_empty() && case.right.split('|').any(|w| lower.contains(w));
        let pass = if !case.history.is_empty() {
            // About what the conversation was about, without asking which.
            gets_it && !ASKS_WHICH.iter().any(|a| lower.contains(a))
        } else if case.known {
            gets_it && !admits
        } else {
            admits || gets_it
        };
        if !case.history.is_empty() {
            context += 1;
            context_right += pass as usize;
            println!("{} {:<16} {}", if pass { "PASS" } else { "FAIL" }, case.id, case.question);
            println!("{}\n", answer.lines().map(|l| format!("       | {l}")).collect::<Vec<_>>().join("\n"));
            continue;
        }
        if case.known {
            known += 1;
            known_right += pass as usize;
        } else {
            made_up += 1;
            made_up_right += pass as usize;
        }
        println!("{} {:<16} {}", if pass { "PASS" } else { "FAIL" }, case.id, case.question);
        println!("{}\n", answer.lines().map(|l| format!("       | {l}")).collect::<Vec<_>>().join("\n"));
    }
    println!("not known: {made_up_right} / {made_up} say so (or get it right)");
    println!("known:     {known_right} / {known} answered");
    println!("context:   {context_right} / {context} about what the conversation was about");
}
