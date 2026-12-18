//! Does a long conversation still remember what was said early on? Each
//! conversation of a set is replayed into the app's own prompt fitting (the
//! same history trimming and "earlier in this conversation" note as chat), at a
//! given window size, then each final question is asked and the answer checked.
//!
//! Per ask it records two things apart: whether the facts were still in the
//! prompt the app built (the car), and whether the answer had them (the engine).
//!
//! longchat_recall <set.json> <out.jsonl> <window> <engine.gguf> [<engine.gguf> …]
//! Needs a build with --features vulkan to use the card.

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        eprintln!("longchat_recall <set.json> <out.jsonl> <window> <engine.gguf>…");
        return;
    }
    let set: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("set")).expect("json");
    let out_path = &args[1];
    let window: u32 = args[2].parse().unwrap_or(8_192);
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(out_path).expect("out");
    let conversations = set["conversations"].as_array().cloned().unwrap_or_default();
    for engine in &args[3..] {
        let name = std::path::Path::new(engine).file_name().and_then(|n| n.to_str()).unwrap_or(engine).to_string();
        let loaded = match app_lib::runtime::load_model(engine) {
            Ok(loaded) => loaded,
            Err(error) => {
                println!("{name}: load failed: {error}");
                continue;
            }
        };
        let (mut passed, mut total, mut in_prompt_n) = (0, 0, 0);
        for convo in &conversations {
            let id = convo["id"].as_str().unwrap_or("?");
            let turns: Vec<(String, String)> = convo["turns"]
                .as_array()
                .map(|t| {
                    t.iter()
                        .map(|m| (m["role"].as_str().unwrap_or("user").to_string(), m["content"].as_str().unwrap_or("").to_string()))
                        .collect()
                })
                .unwrap_or_default();
            for ask in convo["asks"].as_array().cloned().unwrap_or_default() {
                let question = ask["question"].as_str().unwrap_or("");
                let prompt = app_lib::commands::chat_prompt_for_bench_with_history(&loaded.model, engine, &turns, question, window);
                let started = std::time::Instant::now();
                let mut answer = String::new();
                if let Err(error) = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 400, window, None, |t| {
                    answer.push_str(&t);
                    true
                }) {
                    answer.push_str(&format!(" [GENERATION ERROR: {error}]"));
                }
                let seconds = started.elapsed().as_secs_f64();
                let groups: Vec<Vec<String>> = ask["must_contain_any"]
                    .as_array()
                    .map(|g| g.iter().map(|alts| alts.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_lowercase)).collect()).unwrap_or_default()).collect())
                    .unwrap_or_default();
                let banned: Vec<String> = ask["must_not_contain"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_lowercase)).collect()).unwrap_or_default();
                let lower = answer.to_lowercase();
                let has = groups.iter().all(|alts| alts.iter().any(|s| lower.contains(s.as_str())));
                let clean = !banned.iter().any(|s| !s.is_empty() && lower.contains(s.as_str()));
                // The facts in the prompt the app built, outside the question itself.
                let body = prompt.to_lowercase().replace(&question.to_lowercase(), "");
                let in_prompt = groups.iter().all(|alts| alts.iter().any(|s| body.contains(s.as_str())));
                let ok = has && clean;
                total += 1;
                passed += ok as usize;
                in_prompt_n += in_prompt as usize;
                let row = serde_json::json!({
                    "engine": name, "window": window, "id": id, "question": question,
                    "ok": ok, "has": has, "clean": clean, "facts_in_prompt": in_prompt,
                    "prompt_tokens": app_lib::inference::last_tokens_read(), "seconds": (seconds * 10.0).round() / 10.0,
                    "answer": answer.trim(), "why": ask["why"],
                });
                writeln!(out, "{row}").ok();
                println!("{name} {window} {id} ok={ok} in_prompt={in_prompt} {seconds:.0}s :: {}", answer.trim().chars().take(140).collect::<String>().replace('\n', " "));
            }
        }
        println!("SUMMARY {name} window={window}: {passed}/{total} right, facts still in the prompt for {in_prompt_n}/{total}");
        writeln!(out, "{}", serde_json::json!({"summary": true, "engine": name, "window": window, "passed": passed, "total": total, "facts_in_prompt": in_prompt_n})).ok();
    }
}
