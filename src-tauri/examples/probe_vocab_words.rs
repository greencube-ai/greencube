//! How many whole words an engine's own vocabulary holds: pieces that start a
//! word (a leading space) and are letters only. Then which of the given words
//! are whole pieces. A probe for reading spelling from the engine itself.
//!
//! cargo run --release --example probe_vocab_words -- <engine.gguf> word word ...

use app_lib::llm_text::ModelText;
use std::collections::HashSet;

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    let mut words: HashSet<String> = HashSet::new();
    let mut total = 0usize;
    for (_, piece) in loaded.model.tokens(false) {
        total += 1;
        let Ok(piece) = String::from_utf8(piece) else { continue };
        let Some(rest) = piece.strip_prefix(' ') else { continue };
        if rest.chars().count() >= 2 && rest.chars().all(char::is_alphabetic) {
            words.insert(rest.to_lowercase());
        }
    }
    let by_len = |n: usize| words.iter().filter(|w| w.chars().count() >= n).count();
    println!("vocab {total} | whole words {} | >=4 letters {} | >=7 letters {}", words.len(), by_len(4), by_len(7));
    let accented = words.iter().filter(|w| w.chars().any(|c| "áéíóúñü".contains(c))).count();
    println!("words with Spanish accents/ñ: {accented}");
    for word in args {
        let lower = word.to_lowercase();
        let pieces = loaded
            .model
            .str_to_token(&format!(" {word}"), app_lib::llm_text::AddBos::Never)
            .map(|t| t.len())
            .unwrap_or(0);
        println!("{:<18} whole:{:<5} pieces:{}", word, words.contains(&lower), pieces);
    }
}
