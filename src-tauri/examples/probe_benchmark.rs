//! The startup speed test on one engine, as the app runs it, next to what the
//! same engine actually reads at on a real chat prompt.
//!
//! probe_benchmark <engine.gguf>

fn main() {
    let path = std::env::args().nth(1).expect("engine");
    let result = app_lib::benchmark::run_benchmark(&path);
    println!(
        "speed test: reads {:.1} tok/s ({} tokens), writes {:.1} tok/s, on {}",
        result.prefill_tok_per_sec.unwrap_or(0.0),
        result.prefill_tokens.unwrap_or(0),
        result.decode_tok_per_sec.unwrap_or(0.0),
        result.acceleration_mode
    );
    let loaded = app_lib::runtime::load_model(&path).expect("load");
    let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &path, "Explain photosynthesis in two sentences.", 4_096);
    let started = std::time::Instant::now();
    let mut first = None;
    let mut written = 0usize;
    let _ = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 64, 4_096, None, |_| {
        first.get_or_insert(started.elapsed().as_secs_f64());
        written += 1;
        true
    });
    let total = started.elapsed().as_secs_f64();
    let read = app_lib::inference::last_tokens_read();
    let first = first.unwrap_or(total);
    println!(
        "real chat:  reads {:.1} tok/s ({read} tokens), writes {:.1} tok/s",
        read as f64 / first,
        written.saturating_sub(1) as f64 / (total - first).max(0.001)
    );
}
