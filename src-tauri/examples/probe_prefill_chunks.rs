//! What reading a prompt in smaller pieces costs. The chat reads in pieces so
//! Stop is honoured between them; smaller pieces stop sooner, and this
//! measures how much reading speed each size gives up on this machine.
//!
//! cargo run --release --example probe_prefill_chunks -- <engine.gguf>
//! (GREENCUBE_GPU_LAYERS=0 for the processor; a Vulkan build for the card.)

use app_lib::llm_text::ModelText;
use llama_cpp_2::{context::params::LlamaContextParams, llama_batch::LlamaBatch, model::AddBos};
use std::num::NonZeroU32;

fn main() {
    let path = std::env::args().nth(1).expect("engine path");
    let loaded = app_lib::runtime::load_model(&path).expect("model load failed");
    let text = "The river town kept a ledger of every boat that passed, with the cargo, the weather and the name at the helm. "
        .repeat(80);
    let tokens = loaded.model.str_to_token(&text, AddBos::Always).expect("tokenize");
    let tokens = &tokens[..tokens.len().min(2_000)];
    println!("{path}\n{} tokens", tokens.len());
    for round in 1..=3 {
        for chunk in [2048usize, 512, 256, 128] {
            let params = LlamaContextParams::default()
                .with_n_ctx(NonZeroU32::new(4_096))
                .with_n_batch(2_048);
            let mut ctx = loaded.model.new_context(loaded.backend, params).expect("context");
            let started = std::time::Instant::now();
            let mut pos = 0;
            while pos < tokens.len() {
                let end = (pos + chunk).min(tokens.len());
                let mut batch = LlamaBatch::new(end - pos, 1);
                for (i, &token) in tokens[pos..end].iter().enumerate() {
                    batch.add(token, (pos + i) as i32, &[0], pos + i == tokens.len() - 1).expect("add");
                }
                ctx.decode(&mut batch).expect("decode");
                pos = end;
            }
            let secs = started.elapsed().as_secs_f64();
            println!(
                "round {round} chunk {chunk:>3}: {secs:6.2} s, {:6.1} tok/s, one piece {:.2} s",
                tokens.len() as f64 / secs,
                secs * chunk as f64 / tokens.len() as f64
            );
        }
    }
}
