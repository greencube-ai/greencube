//! How long a NEW chat waits for its first word, and why: the app's real chat
//! prompt for a run of first messages of different kinds, each as a new
//! conversation, printing how many prompt tokens had to be read and the time
//! to the first token. With `warm`, the chat instructions are read once first,
//! the way a warm-up after loading would.
//!
//! cargo run --release --example probe_new_chat -- <engine.gguf> [warm]

use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let warm = args.next().as_deref() == Some("warm");
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    // PRIME_CTX / CHAT_CTX: read ahead in one window size and answer in another,
    // the way free memory moves the window between messages in the app.
    let prime_ctx: u32 = std::env::var("PRIME_CTX").ok().and_then(|v| v.parse().ok()).unwrap_or(4_096);
    let chat_ctx: u32 = std::env::var("CHAT_CTX").ok().and_then(|v| v.parse().ok()).unwrap_or(4_096);
    let ask = |message: &str, max_tokens: u32| -> (usize, f64, String) {
        let started = Instant::now();
        if warm {
            app_lib::commands::prime_for_bench_message(loaded.backend, &loaded.model, &model_path, message, chat_ctx);
        }
        let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &model_path, message, chat_ctx);
        let mut first = None;
        let mut out = String::new();
        let _ = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, max_tokens, chat_ctx, None, |piece| {
            if first.is_none() {
                first = Some(started.elapsed().as_secs_f64());
            }
            out.push_str(&piece);
            true
        });
        (app_lib::inference::last_tokens_read(), first.unwrap_or(started.elapsed().as_secs_f64()), out)
    };
    if warm {
        let started = Instant::now();
        let primed = app_lib::commands::prime_chat_instructions(loaded.backend, &loaded.model, &model_path, prime_ctx);
        println!("instructions read ahead: {primed} tokens in {:.1}s", started.elapsed().as_secs_f64());
    }
    for message in [
        "Write a JavaScript function that reverses a string.",
        "What's the capital of Australia? One word.",
        "Explain photosynthesis in two sentences.",
        "¿Qué es la fotosíntesis? Dos frases.",
        "Who made you?",
        "Write a Python function that adds two numbers.",
        "What's the tallest mountain in Africa?",
    ] {
        let (read, seconds, out) = ask(message, 24);
        println!("read {read:5} tokens, first word after {seconds:5.1}s | {message} -> {}", out.replace('\n', " ").chars().take(50).collect::<String>());
    }
}
