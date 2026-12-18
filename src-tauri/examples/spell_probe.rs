//! The spelling repair on its own: how many misspelt questions come back as
//! the clean question, how many clean messages it changes (it must not), and
//! how long it takes. No answers are written.
//!
//! cargo run --release --example spell_probe -- <engine.gguf> <typos-generated.json> <half> [clean-messages.txt]
//!   SPELL_MARGIN, SPELL_EDIT, SPELL_CANDIDATES: try other settings. SPELL_SHOW=1 prints every repair,
//!   SPELL_DEBUG=1 every score. SPELL_FIELD=hard: the version with mistakes on the key words.

use std::time::Instant;

use app_lib::spelling::{repair_with, Settings};

fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| match c {
                'á' => 'a',
                'é' => 'e',
                'í' => 'i',
                'ó' => 'o',
                'ú' | 'ü' => 'u',
                'ñ' => 'n',
                other => other,
            })
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    norm(a) == norm(b)
}

fn env(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

struct Stderr;
impl log::Log for Stderr {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.target().starts_with("app_lib::spelling") {
            println!("   [score] {}", record.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    if std::env::var("SPELL_DEBUG").is_ok() {
        log::set_logger(&Stderr).ok();
        log::set_max_level(log::LevelFilter::Debug);
    }
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let set_path = args.next().expect("set");
    let half = args.next().unwrap_or_else(|| "dev".into());
    let clean_file = args.next();
    let show = std::env::var("SPELL_SHOW").is_ok();
    let field = std::env::var("SPELL_FIELD").unwrap_or_else(|_| "typo".into());
    let defaults = Settings::default();
    let settings = Settings {
        margin: env("SPELL_MARGIN", defaults.margin),
        per_edit: env("SPELL_EDIT", defaults.per_edit),
        max_candidates: env("SPELL_CANDIDATES", defaults.max_candidates as f64) as usize,
        tail: env("SPELL_TAIL", defaults.tail as f64) as usize,
    };
    // SPELL_WORDS=<file>: real words known from the start, one per line, as the app's
    // learned words.
    if let Ok(path) = std::env::var("SPELL_WORDS") {
        app_lib::spelling::keep_written_words_in(std::path::PathBuf::from(path));
    }
    // SPELL_CPU=1: the processor only, as on a laptop without a graphics card.
    let loaded = if std::env::var("SPELL_CPU").is_ok() {
        app_lib::runtime::load_model_cpu_only(&model_path).expect("load")
    } else {
        app_lib::runtime::load_model(&model_path).expect("load")
    };
    let set: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("read")).expect("json");
    let (mut recovered, mut closer, mut worse, mut total, mut ms) = (0, 0, 0, 0, 0u128);
    // Warm the word list once so timings are per message.
    let _ = repair_with(loaded.backend, &loaded.model, &model_path, "warm up", settings);
    for item in set["items"].as_array().unwrap().iter().filter(|it| half == "all" || it["half"] == half.as_str()) {
        let typo = item[field.as_str()].as_str().unwrap();
        let clean = item["clean"].as_str().unwrap();
        if std::env::var("SPELL_DEBUG").is_ok() {
            println!("MSG	{typo}	{clean}");
        }
        let started = Instant::now();
        let out = repair_with(loaded.backend, &loaded.model, &model_path, typo, settings);
        ms += started.elapsed().as_millis();
        total += 1;
        let words_wrong = |s: &str| {
            let a: Vec<String> = s.split_whitespace().map(|w| w.to_string()).collect();
            let b: Vec<String> = clean.split_whitespace().map(|w| w.to_string()).collect();
            a.iter().zip(&b).filter(|(x, y)| !same(x, y)).count() + a.len().abs_diff(b.len())
        };
        let (before, after) = (words_wrong(typo), words_wrong(&out.text));
        if same(&out.text, clean) {
            recovered += 1;
        }
        if after < before {
            closer += 1;
        }
        if after > before {
            worse += 1;
        }
        if show || after > before {
            println!("{} {:?}\n   -> {:?} {:?}", if after > before { "WORSE" } else if after < before { "fixed" } else { "same " }, typo, out.text, out.changes);
        }
    }
    println!(
        "TYPOS {half} {field}: {recovered}/{total} exactly clean, {closer} closer, {worse} worse | avg {:.0} ms | {settings:?}",
        ms as f64 / total.max(1) as f64
    );
    // Clean messages: every change is a mistake.
    let mut cleans: Vec<String> = set["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|it| it["id"].as_str().unwrap().ends_with("#1"))
        .map(|it| it["clean"].as_str().unwrap().to_string())
        .collect();
    if let Some(file) = clean_file {
        cleans.extend(std::fs::read_to_string(file).expect("clean file").lines().filter(|l| !l.trim().is_empty()).map(String::from));
    }
    let (mut changed, mut suspects, mut ms) = (0, 0, 0u128);
    for message in &cleans {
        if std::env::var("SPELL_DEBUG").is_ok() {
            println!("MSG	{message}	");
        }
        let started = Instant::now();
        let out = repair_with(loaded.backend, &loaded.model, &model_path, message, settings);
        ms += started.elapsed().as_millis();
        if out.suspects > 0 {
            suspects += 1;
        }
        if !out.changes.is_empty() {
            changed += 1;
            println!("CHANGED {:?}\n   -> {:?}", message, out.changes);
        }
    }
    println!(
        "CLEAN: {changed}/{} changed (must be 0), {suspects} had an unknown word | avg {:.0} ms",
        cleans.len(),
        ms as f64 / cleans.len().max(1) as f64
    );
}
