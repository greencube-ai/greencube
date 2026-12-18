//! Which words of real messages an engine's spelling repair suspects
//! (2026-10-29). The robot's correctly typed messages had 0 of 1-7 suspects
//! repaired, at 1-21 s a message; this counts the correct words suspected for
//! nothing and the typos still suspected (a typo not suspected is a repair lost).
//!
//! run-example.cmd spell_suspects <engine.gguf> <messages.json: [{"text"|"q"}]> <typos-generated.json>

use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use std::collections::{BTreeMap, HashSet};

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let backend = LlamaBackend::init().expect("backend");
    let params = LlamaModelParams::default().with_vocab_only(true);
    let engine = LlamaModel::load_from_file(&backend, &args[1], &params).expect("engine vocab");
    // Optional: words engines wrote in earlier replies, one per line.
    if let Some(path) = args.get(4) {
        app_lib::spelling::keep_written_words_in(std::path::PathBuf::from(path));
    }
    let suspects = |text: &str| app_lib::spelling::suspects_for_bench(text, &[&engine]);

    let items: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let items = items.as_array().cloned().or_else(|| items["items"].as_array().cloned()).unwrap();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let (mut messages, mut with) = (0, 0);
    for item in &items {
        let text = item["text"].as_str().or_else(|| item["q"].as_str()).unwrap_or_default();
        let found = suspects(text);
        messages += 1;
        with += usize::from(!found.is_empty());
        for word in found {
            *counts.entry(word.to_lowercase()).or_default() += 1;
        }
    }
    println!("CORRECT: {messages} messages, {with} with suspects, {} suspects", counts.values().sum::<usize>());
    let mut sorted: Vec<_> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    println!("  {}", sorted.iter().map(|(w, n)| format!("{w}({n})")).collect::<Vec<_>>().join(" "));

    if let Some(path) = args.get(3) {
        let generated: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut typos, mut kept) = (0, 0);
        let mut missed = Vec::new();
        for item in generated["items"].as_array().unwrap() {
            let clean: HashSet<String> = words(item["clean"].as_str().unwrap()).into_iter().collect();
            for version in ["typo", "hard"] {
                let text = item[version].as_str().unwrap();
                let found: HashSet<String> = suspects(text).iter().map(|w| w.to_lowercase()).collect();
                for word in words(text).into_iter().filter(|w| !clean.contains(w) && w.chars().count() >= 3) {
                    typos += 1;
                    if found.contains(&word) {
                        kept += 1;
                    } else {
                        missed.push(word);
                    }
                }
            }
        }
        println!("TYPOS: {typos} misspelt words, {kept} suspected");
        println!("  not suspected: {}", missed.join(" "));
    }
}
