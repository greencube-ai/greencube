//! What does the app search for a web question, typed the way people type it
//! and after a conversation? scripts/bench/rewrite.json: a friend's real
//! messages that failed (set "dev") and new ones written to check a change
//! without tuning to it ("heldout"). Each case lists word groups; a group
//! passes when one search that would run has every word of it ("a|b" is
//! either). The steps are the app's own (`planned_searches_for_bench`): the
//! follow-up rules, then the searches the engine writes, then every search.
//!
//! cargo run --release --example rewrite_eval -- <engine.gguf> [id-filter]

use std::time::Instant;

#[derive(serde::Deserialize)]
struct Case {
    id: String,
    set: String,
    history: Vec<(String, String)>,
    prompt: String,
    needs: Vec<Vec<String>>,
}

const WINDOW: u32 = 4_096;

fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// One search has every word of the group.
fn group_met(group: &[String], searches: &[String]) -> bool {
    searches.iter().map(|s| plain(s)).any(|search| {
        group.iter().all(|slot| slot.split('|').any(|word| search.contains(&plain(word))))
    })
}

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: rewrite_eval <engine.gguf> [id-filter]");
    let filter = args.next();
    let file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench/rewrite.json");
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(file).expect("cases")).expect("parse");
    let cases: Vec<Case> = cases.into_iter().filter(|c| filter.as_deref().is_none_or(|f| c.id.contains(f))).collect();

    app_lib::embed_router::start_loading(true);
    let wait = Instant::now();
    while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    println!("engine {model_path}, {} cases\n", cases.len());

    let mut score: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    for case in &cases {
        let started = Instant::now();
        let history: Vec<(&str, &str)> = case.history.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
        let (asked, searched, written, all) = app_lib::commands::planned_searches_for_bench(
            loaded.backend,
            &loaded.model,
            &model_path,
            &history,
            &case.prompt,
            WINDOW,
        );
        let met: Vec<bool> = case.needs.iter().map(|group| searched && group_met(group, &all)).collect();
        let pass = met.iter().all(|m| *m);
        let entry = score.entry(case.set.clone()).or_default();
        entry.0 += pass as usize;
        entry.1 += 1;
        println!("{} {:<18} {:5.1}s  {}", if pass { "PASS" } else { "FAIL" }, case.id, started.elapsed().as_secs_f64(), case.prompt);
        if asked != case.prompt {
            println!("       asked as: {asked}");
        }
        if !searched {
            println!("       NOT SEARCHED: the router keeps it off the web");
        }
        println!("       written:  {written:?}");
        println!("       searches: {:?}", all.iter().take(6).collect::<Vec<_>>());
        for (group, ok) in case.needs.iter().zip(&met) {
            if !ok {
                println!("       missing:  {group:?}");
            }
        }
    }
    println!();
    for (set, (pass, total)) in &score {
        println!("{set:<8} {pass} / {total} pass");
    }
}
