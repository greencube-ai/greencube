//! What the person actually reads with Online on: the engine's answer, for
//! every kind of question (`scripts/bench/online-topics*.json`, ONLINE_SET as
//! in online_topics_eval). Each question goes the way chat sends it: to the web
//! when the rules, the router or the engine say so, otherwise straight to the
//! engine; a web search that finds nothing is answered by the engine, as chat
//! does under its "could not verify" notice. "Right" = the answer contains one
//! of the expected words; read the answers file, a keyword is not a judge.
//!
//! cargo run --release --example online_answers_eval -- <engine.gguf> [topic-or-id-filter]
//!
//! Answers go to BENCH_OUT/online-answers-<engine>-<set>.jsonl.

use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(serde::Deserialize)]
struct Case {
    id: String,
    topic: String,
    prompt: String,
    expect: Vec<String>,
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

fn main() {
    if std::env::var("ONLINE_LOG").is_ok_and(|value| value == "1") {
        log::set_logger(Box::leak(Box::new(StderrLog(Instant::now())))).ok();
        log::set_max_level(log::LevelFilter::Info);
    }
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: online_answers_eval <engine.gguf> [filter]");
    let filter = args.next();
    let set = std::env::var("ONLINE_SET").unwrap_or_default();
    let name = if set.is_empty() { "online-topics.json".to_string() } else { format!("online-topics-{set}.json") };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench").join(&name);
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(file).expect("questions")).expect("parse");
    let cases: Vec<Case> = cases
        .into_iter()
        .filter(|c| filter.as_deref().is_none_or(|f| c.topic.contains(f) || c.id.contains(f)))
        .collect();
    let engine = Path::new(&model_path).file_stem().unwrap().to_string_lossy().into_owned();
    let out_dir = std::env::var_os("BENCH_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    // Every run is kept: a second run into the same folder gets -2, -3…
    let stem = format!("online-answers-{engine}-{}", if set.is_empty() { "tuned" } else { &set });
    let out_path = (1..)
        .map(|n| out_dir.join(if n == 1 { format!("{stem}.jsonl") } else { format!("{stem}-{n}.jsonl") }))
        .find(|path| !path.exists())
        .unwrap();

    app_lib::embed_router::start_loading(true);
    let wait = Instant::now();
    while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    println!("engine {engine}, {} questions, router {}", cases.len(), if app_lib::embed_router::ready() { "embedding" } else { "character" });
    // ONLINE_WARM=1: as the app does when Online is switched on, read the
    // web-answer rules before the first question.
    if std::env::var("ONLINE_WARM").is_ok_and(|value| value == "1") {
        let started = Instant::now();
        let kept = app_lib::commands::warm_web_answer_instructions(loaded.backend, &loaded.model, &model_path, WINDOW);
        println!("web answer rules read ahead: {kept} tokens in {:.1}s", started.elapsed().as_secs_f64());
    }

    // Without READ_AB the app's own reading room. READ_AB=100,250 (percent of
    // the old room): each question searched once, live (that answer is
    // kept as "live"), then answered again from the same searches and pages
    // at each reading room, so the rooms differ in nothing else, the
    // internet's time included.
    let rooms: Vec<usize> = std::env::var("READ_AB")
        .ok()
        .map(|list| list.split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_default();
    let mut out = String::new();
    let mut tally: std::collections::BTreeMap<String, (u32, u32, Vec<f64>)> = Default::default();
    // ONLINE_PAUSE=20: seconds between questions, as a person types. Asked
    // back to back, a day of tests from one home connection had the search
    // pages refusing or sending junk (2026-10-13).
    let pause = std::env::var("ONLINE_PAUSE").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    for (index, case) in cases.iter().enumerate() {
        if index > 0 && pause > 0 {
            std::thread::sleep(std::time::Duration::from_secs(pause));
        }
        let passes: Vec<(String, usize)> = if rooms.is_empty() {
            vec![(String::new(), 0)]
        } else {
            app_lib::commands::keep_fetches_for_bench(true);
            std::iter::once(("live".to_string(), rooms[0])).chain(rooms.iter().map(|room| (format!("read{room}"), *room))).collect()
        };
        for (pass, room) in passes {
            app_lib::commands::set_evidence_read_percent_for_bench(room);
            let started = Instant::now();
            let (searched, web) = app_lib::commands::online_answer_for_bench(loaded.backend, &loaded.model, &model_path, &case.prompt, WINDOW);
            let (how, answer) = match web {
                Some(answer) => ("web", answer),
                // Searched and nothing verified: the app's own fallback (its
                // instructions, and without "I have no internet" sentences).
                None if searched => (
                    "engine (web empty)",
                    app_lib::commands::fallback_answer_for_bench(loaded.backend, &loaded.model, &model_path, &[], &case.prompt, WINDOW),
                ),
                None => {
                    let prompt = app_lib::commands::chat_prompt_for_bench_with_history(&loaded.model, &model_path, &[], &case.prompt, WINDOW);
                    let mut raw = String::new();
                    let _ = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 700, WINDOW, None, |piece| {
                        raw.push_str(&piece);
                        true
                    });
                    ("engine", app_lib::commands::clean_reply_for_bench(&raw))
                }
            };
            let seconds = started.elapsed().as_secs_f64();
            let lower = answer.to_lowercase();
            let ok = case.expect.iter().any(|word| lower.contains(&word.to_lowercase()));
            let entry = tally.entry(pass.clone()).or_default();
            entry.0 += ok as u32;
            entry.1 += (how == "web") as u32;
            entry.2.push(seconds);
            println!(
                "{} {:<16} {:<8} {:<19} {:6.1}s  {}",
                if ok { "RIGHT" } else { "MISS " },
                case.id,
                pass,
                how,
                seconds,
                case.prompt
            );
            // The search results, the pages read and what the engine was given,
            // so a later change can be judged against the same evidence.
            let evidence = app_lib::commands::take_web_evidence_for_bench();
            let rejected = app_lib::commands::take_rejected_answers_for_bench();
            out.push_str(
                &serde_json::json!({"id": case.id, "topic": case.topic, "prompt": case.prompt, "pass": pass, "how": how, "right": ok, "seconds": seconds, "answer": answer, "rejected": rejected, "evidence": evidence})
                    .to_string(),
            );
            out.push('\n');
        }
        app_lib::commands::keep_fetches_for_bench(false);
    }
    std::fs::write(&out_path, out).unwrap();
    for (pass, (right, by_web, mut seconds_all)) in tally {
        seconds_all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let total: f64 = seconds_all.iter().sum();
        println!(
            "RESULT {engine} {}{}: {right}/{} right, {by_web} answered from the web, median {:.1}s, total {:.0}s",
            if set.is_empty() { "tuned" } else { &set },
            if pass.is_empty() { String::new() } else { format!(" {pass}") },
            cases.len(),
            seconds_all.get(seconds_all.len() / 2).copied().unwrap_or(0.0),
            total
        );
    }
    println!("answers: {}", out_path.display());
}
