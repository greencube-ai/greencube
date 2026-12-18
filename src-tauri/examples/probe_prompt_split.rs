//! Where two chat prompts part: the first differing token and the text around
//! it. Everything before that point is what a message can reuse from the
//! instructions read ahead, so a split inside the fixed instructions costs every
//! message of that kind a full re-read.
//!
//! cargo run --release --example probe_prompt_split -- <engine.gguf> "<message a>" "<message b>"

use app_lib::llm_text::ModelText;
use app_lib::llm_text::AddBos;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("engine");
    let a = args.next().expect("message a");
    let b = args.next().expect("message b");
    let loaded = app_lib::runtime::load_model(&path).expect("load");
    let pa = app_lib::commands::chat_prompt_for_bench(&loaded.model, &path, &a, 4_096);
    let pb = app_lib::commands::chat_prompt_for_bench(&loaded.model, &path, &b, 4_096);
    let ta = loaded.model.str_to_token(&pa, AddBos::Always).unwrap();
    let tb = loaded.model.str_to_token(&pb, AddBos::Always).unwrap();
    let shared = ta.iter().zip(&tb).take_while(|(x, y)| x == y).count();
    let chars = pa.chars().zip(pb.chars()).take_while(|(x, y)| x == y).count();
    let at: String = pa.chars().skip(chars.saturating_sub(160)).take(160).collect();
    let after_a: String = pa.chars().skip(chars).take(160).collect();
    let after_b: String = pb.chars().skip(chars).take(160).collect();
    for mark in [530usize, 699] { println!("--- a around token {mark}: [{}]", text_at(&loaded.model, &ta, mark - 15, mark + 15)); }
    println!("tokens: a {} b {} shared {shared}\n--- before the split:\n{at}\n--- a goes on:\n{after_a}\n--- b goes on:\n{after_b}", ta.len(), tb.len());
}

#[allow(dead_code)]
fn text_at(model: &llama_cpp_2::model::LlamaModel, tokens: &[llama_cpp_2::token::LlamaToken], from: usize, to: usize) -> String {
    let mut decoder = encoding_rs::UTF_8.new_decoder();
    tokens[from.min(tokens.len())..to.min(tokens.len())]
        .iter()
        .filter_map(|t| model.token_to_piece(*t, &mut decoder, true, None).ok())
        .collect()
}
