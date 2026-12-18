//! Spelling suspects with a second vocabulary (2026-10-19).
//!
//! The repair treats a word as a possible typo when the engine's vocabulary
//! has no whole word for it. Mellum's vocabulary holds few Spanish words, so
//! correct Spanish words were scored for nothing (~1.7 s a message). This
//! counts, for the typo sets and the person's real messages, the suspects with
//! the engine's vocabulary alone and with the router's (EmbeddingGemma) added:
//! correct words no longer suspected save time; typos no longer suspected are
//! repairs lost.
//!
//! run-example.cmd spell_vocab_union <engine.gguf> <router.gguf> <typos-generated.json> <typos.json>

use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use std::collections::HashSet;

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let backend = LlamaBackend::init().expect("backend");
    let params = LlamaModelParams::default().with_vocab_only(true);
    let engine = LlamaModel::load_from_file(&backend, &args[1], &params).expect("engine vocab");
    let router = LlamaModel::load_from_file(&backend, &args[2], &params).expect("router vocab");
    let alone = |text: &str| app_lib::spelling::suspects_for_bench(text, &[&engine]);
    let both = |text: &str| app_lib::spelling::suspects_for_bench(text, &[&engine, &router]);

    // Typo sets: a typo is a word of the misspelt version that the clean one lacks.
    let generated: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[3]).unwrap()).unwrap();
    let (mut typos, mut kept_alone, mut kept_both) = (0, 0, 0);
    let mut lost = Vec::new();
    for item in generated["items"].as_array().unwrap() {
        let clean: HashSet<String> = words(item["clean"].as_str().unwrap()).into_iter().collect();
        for version in ["typo", "hard"] {
            let text = item[version].as_str().unwrap();
            let (a, b): (HashSet<String>, HashSet<String>) =
                (alone(text).iter().map(|w| w.to_lowercase()).collect(), both(text).iter().map(|w| w.to_lowercase()).collect());
            for word in words(text).into_iter().filter(|w| !clean.contains(w) && w.chars().count() >= 3) {
                typos += 1;
                kept_alone += usize::from(a.contains(&word));
                kept_both += usize::from(b.contains(&word));
                if a.contains(&word) && !b.contains(&word) {
                    lost.push(word);
                }
            }
        }
    }
    println!("TYPOS: {typos} misspelt words | suspected with the engine alone {kept_alone} | with the router too {kept_both}");
    println!("  typos the router's words hide (repairs lost): {lost:?}");

    // Correct questions: every suspect is a correct word scored for nothing.
    let clean: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[4]).unwrap()).unwrap();
    let (mut msgs, mut with_a, mut with_b, mut sa, mut sb) = (0, 0, 0, 0, 0);
    for item in clean["items"].as_array().unwrap() {
        let q = item["q"].as_str().unwrap();
        let (a, b) = (alone(q), both(q));
        msgs += 1;
        with_a += usize::from(!a.is_empty());
        with_b += usize::from(!b.is_empty());
        sa += a.len();
        sb += b.len();
    }
    println!("CLEAN QUESTIONS: {msgs} | with a suspect: engine alone {with_a} ({sa} words), with the router {with_b} ({sb} words)");

    // The person's own messages (read-only): what the router's words take off the list.
    let db = std::path::PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.greencube.desktop").join("conversations.db");
    let conn = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let mut stmt = conn.prepare("select distinct content from messages where role = 'user' and length(content) < 400").unwrap();
    let texts: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().flatten().collect();
    let (mut n, mut ra, mut rb) = (0, 0, 0);
    let mut dropped: std::collections::BTreeMap<String, usize> = Default::default();
    for text in &texts {
        if text.split_whitespace().count() > 60 {
            continue;
        }
        let (a, b) = (alone(text), both(text));
        n += 1;
        ra += usize::from(!a.is_empty());
        rb += usize::from(!b.is_empty());
        for word in a.iter().filter(|w| !b.contains(w)) {
            *dropped.entry(word.to_lowercase()).or_default() += 1;
        }
    }
    println!("REAL MESSAGES: {n} | with a suspect: engine alone {ra}, with the router {rb}");
    println!("  words no longer suspected (read them: any typo here is a lost repair):");
    for (word, count) in &dropped {
        print!("{word}({count}) ");
    }
    println!();
}
