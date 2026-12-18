//! Ask an engine a list of messages, each as a new chat, through the app's
//! real chat prompt (and the read-ahead chat does), and print the answers.
//! One message per line in the file; blank lines and lines starting with #
//! are skipped.
//!
//! cargo run --release --example probe_ask -- <engine.gguf> <messages.txt> [max_tokens]

use std::time::Instant;

/// The library's own log lines on stderr when PROBE_LOG is set.
struct Stderr;
impl log::Log for Stderr {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.target().starts_with("app_lib::inference") {
            eprintln!("   [log] {}", record.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    if std::env::var("PROBE_LOG").is_ok() {
        log::set_logger(&Stderr).ok();
        log::set_max_level(log::LevelFilter::Info);
    }
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let file = args.next().expect("messages file");
    let max_tokens: u32 = args.next().and_then(|n| n.parse().ok()).unwrap_or(160);
    let messages = std::fs::read_to_string(&file).expect("read messages");
    // PROBE_NAME: the name a person typed at setup.
    app_lib::commands::remember_user_name(std::env::var("PROBE_NAME").ok().as_deref());
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    app_lib::commands::prime_chat_instructions(loaded.backend, &loaded.model, &model_path, 4_096);
    for message in messages.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        app_lib::commands::prime_for_bench_message(loaded.backend, &loaded.model, &model_path, message, 4_096);
        let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &model_path, message, 4_096);
        let started = Instant::now();
        let mut out = String::new();
        let _ = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, max_tokens, 4_096, None, |piece| {
            out.push_str(&piece);
            true
        });
        println!(
            "Q: {message}\nA ({:.1}s): {}\n",
            started.elapsed().as_secs_f64(),
            out.trim().replace('\n', " ")
        );
    }
}
