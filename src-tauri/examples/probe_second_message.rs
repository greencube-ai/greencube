//! The SECOND message of a chat, the way a real user meets it: instructions
//! read ahead at startup, a first message, a title written in between, then a
//! follow-up carrying the history. Prints how many prompt tokens each message
//! had to read and where the follow-up's prompt first parts from the
//! instructions-only one. A friend's log (2026-10-01, LFM2.5 8B) showed the
//! follow-up reading all 1,549 tokens from nothing (8 s) after the first reused
//! 1,193.
//!
//! cargo run --release --example probe_second_message -- <engine.gguf> [more engines…]
//!
//! Run before every release on E2B, E4B and Mellum: it exits with an error when
//! a message reads the instructions again instead of reusing them. Reuse broke
//! three different ways in three releases (2026-09/10).

use std::time::Instant;

/// The library's own log lines ("Reused …", "Not reusing …"), on stderr.
struct Stderr;
impl log::Log for Stderr {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.target().starts_with("app_lib") {
            eprintln!("   [log] {}", record.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    let mut broken = Vec::new();
    log::set_logger(&Stderr).ok();
    log::set_max_level(log::LevelFilter::Info);
    for model_path in std::env::args().skip(1) {
        let loaded = app_lib::runtime::load_model(&model_path).expect("load");
        println!(
            "\n== {model_path}\n   recurrent={} hybrid={}",
            loaded.model.is_recurrent(),
            loaded.model.is_hybrid()
        );
        let samples = app_lib::commands::chat_instruction_samples(&loaded.model, &model_path, 4_096);
        for (i, sample) in samples.iter().enumerate().skip(1) {
            let shared = samples[0].chars().zip(sample.chars()).take_while(|(a, b)| a == b).count();
            let tail = |p: &str| p.chars().skip(shared).take(70).collect::<String>().replace('\n', "⏎");
            println!("   sample {i} parts at char {shared}: [{}] vs [{}]", tail(&samples[0]), tail(sample));
        }
        let primed = app_lib::commands::prime_chat_instructions(loaded.backend, &loaded.model, &model_path, 4_096);
        println!("   instructions read ahead: {primed} tokens");

        let first = "What are three good ways to save money on groceries each week?";
        let second = "Which one saves the most?";
        let ask = |turns: &[(String, String)], message: &str, max_tokens: u32| -> (String, usize, f64, String) {
            let prompt = app_lib::commands::chat_prompt_for_bench_with_history(
                &loaded.model, &model_path, turns, message, 4_096,
            );
            let started = Instant::now();
            let mut out = String::new();
            let _ = app_lib::inference::generate_streaming(
                loaded.backend, &loaded.model, &prompt, max_tokens, 4_096, None, |piece| {
                    out.push_str(&piece);
                    true
                },
            );
            (prompt, app_lib::inference::last_tokens_read(), started.elapsed().as_secs_f64(), out)
        };

        let (p1, read1, s1, answer) = ask(&[], first, 120);
        println!("   message 1: read {read1:5} tokens, {s1:5.1}s");

        // The title, written between the two messages, as the app does.
        let title_prompt = format!("Conversation:\nPerson: {first}\nAssistant: {}\n\nTitle:", answer.chars().take(300).collect::<String>());
        let _ = app_lib::inference::generate_with(loaded.backend, &loaded.model, &title_prompt, 20, 1_024);

        let turns = vec![("user".to_string(), first.to_string()), ("assistant".to_string(), answer.clone())];
        let (p2, read2, s2, _) = ask(&turns, second, 24);
        println!("   message 2: read {read2:5} tokens, {s2:5.1}s");
        // Each message should read only what is new to it; reading as much as
        // the instructions themselves means they were read again.
        if primed > 0 && (read1 >= primed || read2 >= primed) {
            broken.push(format!("{model_path}: instructions {primed}, message 1 read {read1}, message 2 read {read2}"));
        }

        let shared = p1.chars().zip(p2.chars()).take_while(|(a, b)| a == b).count();
        let around = |p: &str| p.chars().skip(shared.saturating_sub(80)).take(200).collect::<String>().replace('\n', "⏎");
        println!("   prompts share the first {shared} chars (message 1 prompt {} chars)", p1.chars().count());
        println!("   message 1 there: {}", around(&p1));
        println!("   message 2 there: {}", around(&p2));
    }
    if broken.is_empty() {
        println!("
PASS: every message reused the instructions.");
    } else {
        println!("
FAIL: reuse is broken:");
        for line in &broken {
            println!("   {line}");
        }
        std::process::exit(1);
    }
}
