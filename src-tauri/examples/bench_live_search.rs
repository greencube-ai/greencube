//! The live-search evaluation from a terminal: 14 questions that need the web
//! (weather, prices, news, next matches, follow-ups like "at what time?"),
//! answered through the app's real search pipeline with Online on, and graded
//! as the app's own eval button grades them. Needs the internet.
//!
//! cargo run --release --example bench_live_search -- <engine.gguf>
//!
//! Every answer goes to BENCH_OUT/<engine>-live-search.jsonl.

use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The app's own log lines, to stderr with seconds since start: how long each
/// search step takes, and whether any runs twice (0.1.41 audit, item 12).
struct StderrLog(Instant);

impl log::Log for StderrLog {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) && record.target().starts_with("app") {
            eprintln!("{:>8.2}s {} {}", self.0.elapsed().as_secs_f64(), record.level(), record.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    let logger: &'static StderrLog = Box::leak(Box::new(StderrLog(Instant::now())));
    log::set_logger(logger).expect("logger");
    log::set_max_level(log::LevelFilter::Info);
    let model_path = std::env::args().nth(1).expect("usage: bench_live_search <engine.gguf>");
    let engine = Path::new(&model_path).file_stem().unwrap().to_string_lossy().into_owned();
    let out_dir = std::env::var_os("BENCH_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let results = app_lib::commands::live_search_eval_for_bench(loaded.backend, &loaded.model, &model_path, 4_096);
    let mut out = String::new();
    let mut passed = 0;
    for r in &results {
        passed += r.passed as usize;
        println!(
            "{} {:<14} {:>6.1}s {:<16} {}",
            if r.passed { "PASS" } else { "FAIL" },
            r.category,
            r.latency_ms as f64 / 1000.0,
            r.outcome,
            r.prompt
        );
        out.push_str(
            &json!({"prompt": r.prompt, "category": r.category, "answer": r.answer, "outcome": r.outcome,
                    "passed": r.passed, "seconds": r.latency_ms as f64 / 1000.0, "note": r.note, "rejected": r.rejected})
            .to_string(),
        );
        out.push('\n');
    }
    // Every run is kept: a second run into the same folder gets -2, -3…
    let out_path = (1..)
        .map(|n| out_dir.join(if n == 1 { format!("{engine}-live-search.jsonl") } else { format!("{engine}-live-search-{n}.jsonl") }))
        .find(|path| !path.exists())
        .unwrap();
    std::fs::write(out_path, out).unwrap();
    println!("RESULT {engine} live search: {passed}/{} passed", results.len());
}
