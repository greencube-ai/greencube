//! Two requests that share a long start, like Code's rounds or a chat's next
//! message, through the chat's real generation path. Before 2026-09-27 the
//! second one failed with "Failed to run prefill batch" on recurrent and
//! hybrid engines (LFM2, Qwen3.5), which cannot be wound back to an earlier word.
//!
//! cargo run --release --example probe_reuse -- <engine.gguf> [more engines…]

fn main() {
    let shared = "You are a careful programmer. ".repeat(60);
    for path in std::env::args().skip(1) {
        let loaded = app_lib::runtime::load_model(&path).expect("model load failed");
        println!(
            "\n== {path}\n   recurrent={} hybrid={}",
            loaded.model.is_recurrent(),
            loaded.model.is_hybrid()
        );
        for (round, ask) in [
            "Write a JavaScript function that adds two numbers.",
            "Write a JavaScript function that reverses a string.",
            "Write a JavaScript function that reverses a string. Add a comment.",
        ]
        .iter()
        .enumerate()
        {
            let prompt = format!("{shared}\n\n{ask}\n");
            let mut out = String::new();
            let result = app_lib::inference::generate_streaming(
                loaded.backend,
                &loaded.model,
                &prompt,
                48,
                4_096,
                None,
                |piece| {
                    out.push_str(&piece);
                    true
                },
            );
            match result {
                Ok(stop) => println!("   round {}: OK ({stop:?}, {} chars)", round + 1, out.len()),
                Err(error) => println!("   round {}: FAILED — {error}", round + 1),
            }
        }
    }
}
