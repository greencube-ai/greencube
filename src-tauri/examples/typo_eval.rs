//! Ask an engine the misspelling set (scripts/bench/typos-generated.json)
//! through the app's real chat prompt, each as a new chat, and write one JSON
//! line per answer. Graded by scripts/bench/grade-typos.cjs.
//!
//! cargo run --release --example typo_eval -- <engine.gguf> <typos-generated.json> <out.jsonl> <modes> [half]
//!   modes: comma list of clean, typo, hard (mistakes on the key words), fixed
//!   and hardfixed (those after the app's own spelling repair). half: dev,
//!   held or all (default dev).

use std::io::Write;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let set_path = args.next().expect("set");
    let out_path = args.next().expect("out");
    let modes: Vec<String> = args.next().unwrap_or_else(|| "clean,typo".into()).split(',').map(String::from).collect();
    let half = args.next().unwrap_or_else(|| "dev".into());
    let set: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("read set")).expect("json");
    let items: Vec<&serde_json::Value> = set["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|it| half == "all" || it["half"] == half.as_str())
        .collect();
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    app_lib::commands::prime_chat_instructions(loaded.backend, &loaded.model, &model_path, 4_096);
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&out_path).expect("out");
    let engine = std::path::Path::new(&model_path).file_stem().unwrap().to_string_lossy().to_string();
    for item in items {
        let long = item["minWords"].as_u64().unwrap_or(0) > 0;
        for mode in &modes {
            let started = Instant::now();
            let message = match mode.as_str() {
                "clean" => item["clean"].as_str().unwrap().to_string(),
                "typo" | "hard" => item[mode.as_str()].as_str().unwrap().to_string(),
                "fixed" | "hardfixed" => app_lib::commands::repaired_spelling_for_bench(
                    loaded.backend,
                    &loaded.model,
                    &model_path,
                    item[if mode == "fixed" { "typo" } else { "hard" }].as_str().unwrap(),
                ),
                other => panic!("unknown mode {other}"),
            };
            let repair_ms = started.elapsed().as_millis();
            app_lib::commands::prime_for_bench_message(loaded.backend, &loaded.model, &model_path, &message, 4_096);
            let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &model_path, &message, 4_096);
            let mut answer = String::new();
            let _ = app_lib::inference::generate_streaming(
                loaded.backend,
                &loaded.model,
                &prompt,
                if long { 700 } else { 220 },
                4_096,
                None,
                |piece| {
                    answer.push_str(&piece);
                    true
                },
            );
            let line = serde_json::json!({
                "engine": engine, "id": item["id"], "half": item["half"], "lang": item["lang"], "mode": mode,
                "asked": message, "answer": answer.trim(), "secs": started.elapsed().as_secs_f64(), "repair_ms": repair_ms,
            });
            writeln!(out, "{line}").unwrap();
            out.flush().ok();
            eprintln!("{} [{mode}] {:.1}s", item["id"], started.elapsed().as_secs_f64());
        }
    }
}
