//! Does Online find the answer, for every kind of question people ask?
//! Fifty-odd questions over thirteen topics, English and Spanish
//! (`scripts/bench/online-topics.json`), none of them used while building the
//! sources. No engine: for each question it shows whether the app would search
//! without asking the engine, then gathers the evidence as chat would and
//! checks the answer is in it. Live topics (news, prices, weather) only check
//! the evidence is about the right thing; read those in the output file.
//!
//! cargo run --release --example online_topics_eval [topic-or-id-filter]
//!
//! Evidence goes to BENCH_OUT/online-topics.jsonl.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

#[derive(serde::Deserialize)]
struct Case {
    id: String,
    topic: String,
    lang: String,
    prompt: String,
    expect: Vec<String>,
}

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
    if std::env::var("ONLINE_LOG").is_ok_and(|v| v == "1") {
        log::set_logger(Box::leak(Box::new(StderrLog(Instant::now())))).ok();
        log::set_max_level(log::LevelFilter::Info);
    }
    let filter = std::env::args().nth(1);
    // ONLINE_SET=heldout reads online-topics-heldout.json: questions never
    // looked at while fixing anything, for a fair check of a change.
    let name = match std::env::var("ONLINE_SET") {
        Ok(set) if !set.is_empty() => format!("online-topics-{set}.json"),
        _ => "online-topics.json".to_string(),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench").join(name);
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(file).expect("questions")).expect("parse");
    let cases: Vec<Case> = cases
        .into_iter()
        .filter(|c| filter.as_deref().is_none_or(|f| c.topic.contains(f) || c.id.contains(f)))
        .collect();
    let out_dir = std::env::var_os("BENCH_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    // Every run is kept: a second run into the same folder gets -2, -3…
    let out_path = (1..)
        .map(|n| out_dir.join(if n == 1 { "online-topics.jsonl".to_string() } else { format!("online-topics-{n}.jsonl") }))
        .find(|path| !path.exists())
        .unwrap();
    let mut out = String::new();

    // The router Sprout and up use (Seed has only the character one).
    app_lib::embed_router::start_loading(true);
    let wait = Instant::now();
    while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    println!("embedding router: {}", if app_lib::embed_router::ready() { "loaded" } else { "NOT loaded (character router)" });

    // topic -> (questions, found the answer, searched without the engine)
    let mut topics: BTreeMap<String, (u32, u32, u32)> = BTreeMap::new();
    let started = Instant::now();
    for case in &cases {
        let asked = Instant::now();
        let seen = app_lib::commands::online_evidence_for_bench(&case.prompt, 4_096);
        let seconds = asked.elapsed().as_secs_f64();
        let evidence = seen.evidence.clone().unwrap_or_default();
        let lower = evidence.to_lowercase();
        let found = case.expect.iter().any(|word| lower.contains(&word.to_lowercase()));
        let route = match seen.searched_without_engine {
            Some(true) => "web",
            Some(false) => "NO-WEB",
            None => "engine",
        };
        println!(
            "{:<14} {:<6} {:<5} {:5.1}s {:>2} pages  {}  {}",
            case.id,
            route,
            if found { "FOUND" } else if evidence.is_empty() { "EMPTY" } else { "miss" },
            seconds,
            seen.sources.len(),
            case.lang,
            case.prompt
        );
        let entry = topics.entry(case.topic.clone()).or_default();
        entry.0 += 1;
        entry.1 += found as u32;
        entry.2 += (route == "web") as u32;
        out.push_str(
            &serde_json::json!({
                "id": case.id, "topic": case.topic, "prompt": case.prompt, "route": route,
                "found": found, "seconds": seconds, "sources": seen.sources, "evidence": evidence,
            })
            .to_string(),
        );
        out.push('\n');
    }
    std::fs::write(&out_path, out).unwrap();

    println!("\n{:<26} {:>9} {:>14}", "topic", "found", "searched alone");
    let (mut all, mut all_found) = (0, 0);
    for (topic, (asked, found, alone)) in &topics {
        println!("{topic:<26} {found:>4} / {asked:<3} {alone:>8} / {asked}");
        all += asked;
        all_found += found;
    }
    println!(
        "\nall: {all_found} / {all} found ({:.0}%), {:.0} s",
        100.0 * all_found as f64 / all.max(1) as f64,
        started.elapsed().as_secs_f64()
    );
    println!("evidence: {}", out_path.display());
}
