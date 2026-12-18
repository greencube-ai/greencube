//! A real conversation with Online on, replayed message by message with its
//! history, the way chat answers it (`chat_turn_for_bench`):
//! scripts/bench/sessions.json. Facts on the web change daily, so each answer
//! is checked for what does not: it went to the web, it names what was asked
//! about, and it does not give up ("could not verify", "I do not have").
//! Read the answers: these checks are not a judge of whether they are right.
//!
//! cargo run --release --example session_replay -- <engine.gguf>
//! TIER=seed for a Seed machine: no embedding router. SESSIONS=<file> for
//! other conversations; ONLINE_LOG=1 for the app's own log lines;
//! SHOW_REJECTED=1 for the answers written and thrown away.

use std::time::Instant;

#[derive(serde::Deserialize)]
struct Turn {
    say: String,
    about: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Session {
    id: String,
    turns: Vec<Turn>,
}

const WINDOW: u32 = 4_096;

/// The app's own lines, with seconds since start, when ONLINE_LOG=1.
struct StderrLog(Instant);
impl log::Log for StderrLog {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) && record.target().starts_with("app") {
            eprintln!("{:>8.2}s {}", self.0.elapsed().as_secs_f64(), record.args());
        }
    }
    fn flush(&self) {}
}

/// An answer that says it has nothing.
const GAVE_UP: &[&str] = &[
    "could not verify", "did not return a verified", "could not find a reliable", "i do not have", "i don't have",
    "no he podido", "no tengo", "no dispongo",
];

fn main() {
    if std::env::var("ONLINE_LOG").is_ok_and(|v| v == "1") {
        log::set_logger(Box::leak(Box::new(StderrLog(Instant::now())))).ok();
        log::set_max_level(log::LevelFilter::Info);
    }
    let model_path = std::env::args().nth(1).expect("usage: session_replay <engine.gguf>");
    // SESSIONS=<file> replays other conversations in the same format.
    let file = std::env::var("SESSIONS").map(std::path::PathBuf::from).unwrap_or_else(|_| {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench/sessions.json")
    });
    let sessions: Vec<Session> = serde_json::from_str(&std::fs::read_to_string(file).expect("sessions")).expect("parse");
    // TIER=seed: as on a Seed machine, which never loads the embedding router
    // and routes with the learned word patterns (docs/TIERS.md).
    if std::env::var("TIER").as_deref() != Ok("seed") {
        app_lib::embed_router::start_loading(true);
        let wait = Instant::now();
        while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    // SHOW_REJECTED=1: the answers written and thrown away, with the reason.
    let show_rejected = std::env::var("SHOW_REJECTED").is_ok_and(|v| v == "1");
    if show_rejected {
        app_lib::commands::collect_rejected_answers_for_bench();
    }
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let (mut good, mut total) = (0, 0);
    for session in &sessions {
        println!("== {}\n", session.id);
        let mut history: Vec<(String, String)> = Vec::new();
        for turn in &session.turns {
            let started = Instant::now();
            let (asked, searched, how, answer) = app_lib::commands::chat_turn_for_bench(
                loaded.backend,
                &loaded.model,
                &model_path,
                &history,
                &turn.say,
                WINDOW,
            );
            let lower = answer.to_lowercase();
            let mut problems = Vec::new();
            if !searched {
                problems.push("not searched".to_string());
            }
            if GAVE_UP.iter().any(|g| lower.contains(g)) {
                problems.push("gave up".to_string());
            }
            for word in &turn.about {
                if !word.split('|').any(|w| lower.contains(w)) {
                    problems.push(format!("does not name {word}"));
                }
            }
            total += 1;
            good += problems.is_empty() as usize;
            println!("{} {:<18} {:5.0}s  {}", if problems.is_empty() { "GOOD" } else { "BAD " }, how, started.elapsed().as_secs_f64(), turn.say);
            eprintln!("======== turn done: {}", turn.say);
            if asked != turn.say {
                println!("       asked as: {asked}");
            }
            for problem in &problems {
                println!("       - {problem}");
            }
            if show_rejected {
                for rejected in app_lib::commands::take_rejected_answers_for_bench() {
                    println!("       rejected: {}", rejected.replace('\n', " / "));
                }
            }
            println!("{}\n", answer.lines().map(|l| format!("       | {l}")).collect::<Vec<_>>().join("\n"));
            history.push(("user".to_string(), turn.say.clone()));
            history.push(("assistant".to_string(), answer));
        }
    }
    println!("{good} / {total} good");
}
