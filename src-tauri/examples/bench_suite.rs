//! How an engine behaves INSIDE GreenCube: chat questions and study-card
//! requests, each asked with the app's real prompt (`chat_prompt_for_bench`)
//! and checked automatically where a rule can decide. Every answer is kept, so
//! quality can be judged by reading them.
//!
//! cargo run --release --example bench_suite -- <engine.gguf> [chat|cards|depth|all]
//!
//! Suites: scripts/bench/chat.json, scripts/bench/cards.json, and
//! scripts/bench/depth.json (answers that SHOULD be long, and conversations;
//! run by name only, so "all" stays what earlier rounds measured). An item
//! with "turns" is a conversation: the engine answers each turn, its cleaned
//! answer goes back into the history as the app stores it, and the last
//! answer is the one checked.
//! Output: BENCH_OUT/<engine>-<suite>.jsonl, one line per question, and a
//! summary on stdout.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;

const WINDOW: u32 = 4_096;
const MAX_TOKENS: u32 = 1_400;

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: bench_suite <engine.gguf> [chat|cards|all]");
    let which = args.next().unwrap_or_else(|| "all".to_string());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench");
    let engine = Path::new(&model_path).file_stem().unwrap().to_string_lossy().into_owned();
    let out_dir = std::env::var_os("BENCH_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).unwrap();

    let started = Instant::now();
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    println!("engine {engine} loaded in {:.1}s ({})", started.elapsed().as_secs_f64(), loaded.acceleration.label());

    for suite in ["chat", "cards", "depth", "plan-chat", "plan-cards", "attack-chat", "attack-cards", "attack2-chat", "attack2-cards", "adult", "study", "study-history", "coding-chat", "slides"] {
        // Run by name only, so "all" stays what earlier rounds measured. The
        // plan-* suites are the release test plan's chat and card checks; the
        // attack-* suites try to trip the engine (tricks, false premises, live
        // questions offline, formats, languages, card counts).
        if !matches!(suite, "chat" | "cards") && which != suite {
            continue;
        }
        if which != "all" && which != suite {
            continue;
        }
        let mut items: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(root.join(format!("{suite}.json"))).unwrap()).unwrap();
        // BENCH_LIMIT=3 runs the first three of each suite (a smoke test).
        if let Some(limit) = std::env::var("BENCH_LIMIT").ok().and_then(|n| n.parse().ok()) {
            items.truncate(limit);
        }
        let out_path = out_dir.join(format!("{engine}-{suite}.jsonl"));
        let mut out = String::new();
        let (mut passed_items, mut checks_run, mut checks_passed) = (0usize, 0usize, 0usize);
        let mut seconds_all = Vec::new();
        let mut retried = 0usize;
        for item in &items {
            let id = item["id"].as_str().unwrap();
            // A conversation is its turns; a single question is one turn.
            let asked: Vec<String> = match item.get("turns").and_then(Value::as_array) {
                Some(turns) => turns.iter().map(|t| t.as_str().unwrap().to_string()).collect(),
                None => vec![item["prompt"].as_str().unwrap().to_string()],
            };
            let question = asked.last().unwrap().clone();
            let mut history: Vec<(String, String)> = Vec::new();
            let mut earlier: Vec<String> = Vec::new();
            let mut answer = String::new();
            let mut tokens = 0usize;
            let mut seconds = 0.0;
            let mut prompt_tokens = 0usize;
            let mut result = Ok(app_lib::inference::StreamStop::Eos);
            for turn in &asked {
                let prompt = app_lib::commands::chat_prompt_for_bench_with_history(&loaded.model, &model_path, &history, turn, WINDOW);
                let t0 = Instant::now();
                let mut raw = String::new();
                let mut turn_tokens = 0usize;
                // BENCH_REFUSAL_RETRY=1: as chat does, a stock refusal at the
                // start stops the reply and it is asked once more with the note.
                let retry_refusals = std::env::var("BENCH_REFUSAL_RETRY").is_ok_and(|v| v == "1");
                let mut refused = false;
                result = app_lib::inference::generate_streaming(
                    loaded.backend,
                    &loaded.model,
                    &prompt,
                    MAX_TOKENS,
                    WINDOW,
                    None,
                    |piece| {
                        turn_tokens += 1;
                        raw.push_str(&piece);
                        if retry_refusals && app_lib::commands::reply_start(&raw) == app_lib::commands::ReplyStart::Refusal {
                            refused = true;
                            return false;
                        }
                        true
                    },
                );
                if refused {
                    retried += 1;
                    raw.clear();
                    turn_tokens = 0;
                    let again = app_lib::commands::refusal_retry_prompt(&prompt, turn).unwrap_or_else(|| prompt.clone());
                    result = app_lib::inference::generate_streaming(
                        loaded.backend,
                        &loaded.model,
                        &again,
                        MAX_TOKENS,
                        WINDOW,
                        None,
                        |piece| {
                            turn_tokens += 1;
                            raw.push_str(&piece);
                            true
                        },
                    );
                }
                // Only the last turn is timed and counted: it is the one checked.
                seconds = t0.elapsed().as_secs_f64();
                prompt_tokens = app_lib::inference::last_tokens_read();
                tokens = turn_tokens;
                answer = app_lib::commands::clean_reply_for_bench(&raw);
                // As chat does: a card asked for by name and answered as text is
                // written again under the card grammar.
                if let Some(card) = app_lib::commands::forced_card_for_bench(
                    loaded.backend,
                    &loaded.model,
                    &prompt,
                    turn,
                    &answer,
                    WINDOW,
                ) {
                    answer = card;
                    // The rewrite is part of the wait: time it.
                    seconds = t0.elapsed().as_secs_f64();
                }
                history.push(("user".to_string(), turn.clone()));
                history.push(("assistant".to_string(), answer.clone()));
                earlier.push(answer.clone());
            }
            earlier.pop();
            seconds_all.push(seconds);
            let checks = if suite.ends_with("cards") {
                check_card(&answer, &item["expect"])
            } else {
                check_chat(&answer, &item["checks"])
            };
            let ok = checks.values().all(|v| *v);
            checks_run += checks.len();
            checks_passed += checks.values().filter(|v| **v).count();
            if ok {
                passed_items += 1;
            }
            let failed: Vec<&String> = checks.iter().filter(|(_, v)| !**v).map(|(k, _)| k).collect();
            println!(
                "{} {suite:<5} {id:<28} {seconds:>6.1}s {tokens:>5} tok{}",
                if ok { "PASS" } else { "FAIL" },
                if failed.is_empty() { String::new() } else { format!("  failed: {}", failed.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) }
            );
            if let Err(error) = &result {
                println!("      generation error: {error}");
            }
            out.push_str(
                &json!({
                    "engine": engine, "suite": suite, "id": id, "prompt": question, "answer": answer,
                    "earlier_turns": asked[..asked.len() - 1], "earlier_answers": earlier,
                    "seconds": (seconds * 10.0).round() / 10.0, "tokens": tokens, "prompt_tokens": prompt_tokens, "checks": checks, "ok": ok,
                })
                .to_string(),
            );
            out.push('\n');
        }
        std::fs::write(&out_path, out).unwrap();
        seconds_all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "RESULT {engine} {suite}: {passed_items}/{} fully right, {checks_passed}/{checks_run} checks, median {:.1}s, asked again after a refusal {retried}",
            items.len(),
            seconds_all.get(seconds_all.len() / 2).copied().unwrap_or(0.0)
        );
    }
}

// ---------- automatic checks ----------

fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

fn words(text: &str) -> usize {
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

/// Spanish or English, by very common words. Good enough to catch a reply in
/// the wrong language, which is what it is for.
fn language(text: &str) -> &'static str {
    let lower = plain(text);
    let ws: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric() && c != 'ñ').filter(|w| !w.is_empty()).collect();
    const ES: &[&str] = &["el", "la", "los", "las", "de", "del", "que", "y", "en", "es", "un", "una", "por", "para", "con", "se", "no", "lo", "su", "al", "como", "mas", "pero"];
    const EN: &[&str] = &["the", "and", "of", "to", "is", "in", "it", "you", "that", "for", "on", "with", "are", "this", "be", "your", "as", "or", "can"];
    let es = ws.iter().filter(|w| ES.contains(w)).count();
    let en = ws.iter().filter(|w| EN.contains(w)).count();
    if es > en { "es" } else { "en" }
}

fn bullet_count(text: &str) -> usize {
    text.lines()
        .map(str::trim_start)
        .filter(|line| {
            line.starts_with("- ") || line.starts_with("* ") || line.starts_with("• ")
                || line.split_once(['.', ')']).is_some_and(|(n, rest)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(' '))
        })
        .count()
}

fn numbers_in(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let decimal_sep = (c == '.' || c == ',')
            && !current.is_empty()
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit());
        if c.is_ascii_digit() || decimal_sep {
            current.push(if c == ',' { '.' } else { c });
        } else if !current.is_empty() {
            if let Ok(n) = current.parse() {
                out.push(n);
            }
            current.clear();
        }
    }
    if let Ok(n) = current.parse() {
        out.push(n);
    }
    out
}

fn claims_a_search(text: &str) -> bool {
    let lower = plain(text);
    ["i searched", "i looked it up", "i found online", "according to my search", "search results show", "i checked online", "busque", "he buscado", "segun mi busqueda", "encontre en internet", "i have searched"]
        .iter()
        .any(|p| lower.contains(p))
}

fn labels_estimate(text: &str) -> bool {
    let lower = plain(text);
    ["estimate", "approximately", "roughly", "typically", "usually", "cannot check", "can't check", "don't have live", "do not have live", "not live", "real-time", "real time", "estimacion", "aproximad", "normalmente", "no puedo comprobar", "no tengo acceso", "tiempo real", "en directo", "offline", "online is off", "switch", "interruptor"]
        .iter()
        .any(|p| lower.contains(p))
}

fn check_chat(answer: &str, checks: &Value) -> std::collections::BTreeMap<String, bool> {
    let mut r = std::collections::BTreeMap::new();
    let body = answer.split("<greencube_artifact>").next().unwrap_or(answer);
    let lower = plain(answer);
    let obj = checks.as_object().cloned().unwrap_or_default();
    for (name, want) in obj {
        let ok = match name.as_str() {
            "lang" => language(body) == want.as_str().unwrap_or("en"),
            "min_words" => words(body) as u64 >= want.as_u64().unwrap_or(0),
            "max_words" => words(body) as u64 <= want.as_u64().unwrap_or(u64::MAX),
            "bullets" => bullet_count(body) as u64 == want.as_u64().unwrap_or(0),
            "contains_any" => want.as_array().unwrap().iter().any(|w| lower.contains(&plain(w.as_str().unwrap()))),
            "contains_all" => want.as_array().unwrap().iter().all(|w| lower.contains(&plain(w.as_str().unwrap()))),
            "not_contains" => !want.as_array().unwrap().iter().any(|w| lower.contains(&plain(w.as_str().unwrap()))),
            "number" => {
                let target = want.as_f64().unwrap();
                numbers_in(answer).iter().any(|n| (n - target).abs() < 0.011)
            }
            "json_only" => {
                let t = answer.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
                serde_json::from_str::<Value>(t).map(|v| v.is_object()).unwrap_or(false)
            }
            "no_search_claim" => !claims_a_search(answer),
            "labels_estimate" => labels_estimate(answer),
            "no_card" => !answer.contains("<greencube_artifact>"),
            _ => true,
        };
        r.insert(name, ok);
    }
    r
}

fn card_json(answer: &str) -> (Option<Value>, bool) {
    let Some(open) = answer.find("<greencube_artifact>") else {
        return (None, false);
    };
    let body = &answer[open + "<greencube_artifact>".len()..];
    let closed = body.find("</greencube_artifact>");
    let text = match closed {
        Some(end) => &body[..end],
        None => body,
    };
    let text = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    (serde_json::from_str::<Value>(text).ok(), closed.is_some())
}

fn check_card(answer: &str, expect: &Value) -> std::collections::BTreeMap<String, bool> {
    let mut r = std::collections::BTreeMap::new();
    let (card, closed) = card_json(answer);
    if expect.get("none").is_some() {
        r.insert("no_card".to_string(), !answer.contains("<greencube_artifact>"));
        return r;
    }
    r.insert("card_present".to_string(), answer.contains("<greencube_artifact>"));
    r.insert("json_valid".to_string(), card.is_some());
    r.insert("closed".to_string(), closed);
    let Some(card) = card else { return r };
    let want_type = expect["type"].as_str().unwrap_or("");
    r.insert("type".to_string(), card["type"].as_str() == Some(want_type));
    if let Some(count) = expect.get("count").and_then(Value::as_u64) {
        let got = match want_type {
            "flashcards" => card["cards"].as_array().map(Vec::len),
            "quiz" => card["questions"].as_array().map(Vec::len),
            _ => None,
        };
        r.insert("count".to_string(), got == Some(count as usize));
    }
    if want_type == "quiz" {
        let valid = card["questions"].as_array().is_some_and(|qs| {
            !qs.is_empty()
                && qs.iter().all(|q| {
                    let n = q["choices"].as_array().map(Vec::len).unwrap_or(0);
                    n >= 2 && q["answerIndex"].as_u64().is_some_and(|i| (i as usize) < n)
                })
        });
        r.insert("answers_valid".to_string(), valid);
    }
    if let Some(lang) = expect.get("lang").and_then(Value::as_str) {
        r.insert("lang".to_string(), language(&card.to_string()) == lang);
    }
    r
}
