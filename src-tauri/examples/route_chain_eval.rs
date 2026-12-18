//! The whole routing chain as chat runs it — the router first, the engine
//! under a grammar when the router is unsure — over held-out messages, with
//! the character router (as Seed has it) and with the embedding router (as
//! Sprout and up have it). Reports accuracy, how often the engine had to be
//! asked, time per message, and this process's memory with both loaded.
//!
//! route_chain_eval <engine.gguf> <heldout.tsv> [more.tsv …]

use app_lib::routing::Route;
use std::time::Instant;

fn read_tsv(path: &str) -> Vec<(Route, String, String)> {
    std::fs::read_to_string(path)
        .expect("read")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let route = Route::from_label(p.next()?.trim())?;
            let lang = p.next()?.trim().to_string();
            Some((route, lang, p.next()?.trim().to_string()))
        })
        .collect()
}

fn rss_mb() -> f64 {
    let mut sys = sysinfo::System::new();
    let pid = sysinfo::get_current_pid().expect("pid");
    sys.refresh_process(pid);
    sys.process(pid).map(|p| p.memory() as f64 / 1_048_576.0).unwrap_or(0.0)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let engine = args.next().expect("engine");
    let sets: Vec<String> = args.collect();
    let messages: Vec<(Route, String, String)> = sets.iter().flat_map(|s| read_tsv(s)).collect();
    let loaded = app_lib::runtime::load_model(&engine).expect("load engine");
    println!("{} held-out messages; memory with the engine: {:.0} MB", messages.len(), rss_mb());
    if messages.is_empty() {
        // Memory only: the embedder beside the engine, before any routing ran.
        let before = rss_mb();
        app_lib::embed_router::start_loading(true);
        while !app_lib::embed_router::ready() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = app_lib::routing::classify("what is the weather in Madrid tomorrow");
        println!("embedding router alone: +{:.0} MB", rss_mb() - before);
        return;
    }

    for with_embedder in [false, true] {
        if with_embedder {
            app_lib::embed_router::start_loading(true);
            let wait = Instant::now();
            while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            assert!(app_lib::embed_router::ready(), "embedding router did not load");
            println!("\n== embedding router; memory now {:.0} MB", rss_mb());
        } else {
            println!("\n== character router (Seed)");
        }
        let (mut right, mut asked_engine, mut total_ms, mut engine_ms) = (0, 0, 0.0, 0.0);
        let mut wrong = Vec::new();
        for (expected, _lang, text) in &messages {
            let t = Instant::now();
            let route = match app_lib::routing::classify(text) {
                Some((route, _)) => route,
                None => {
                    asked_engine += 1;
                    let e = Instant::now();
                    let label = app_lib::inference::classify_route_with(loaded.backend, &loaded.model, text, 4_096)
                        .unwrap_or_else(|_| "CHAT".into());
                    engine_ms += e.elapsed().as_secs_f64() * 1000.0;
                    Route::from_label(&label).unwrap_or(Route::Chat)
                }
            };
            total_ms += t.elapsed().as_secs_f64() * 1000.0;
            if route == *expected {
                right += 1;
            } else {
                wrong.push(format!("{} -> {}  {}", expected.label(), route.label(), text.chars().take(70).collect::<String>()));
            }
        }
        let n = messages.len() as f64;
        println!(
            "right {right}/{} ({:.1}%) | engine asked {asked_engine} times ({:.0}%) | {:.0} ms per message on average ({:.0} s in the engine)",
            messages.len(),
            right as f64 * 100.0 / n,
            asked_engine as f64 * 100.0 / n,
            total_ms / n,
            engine_ms / 1000.0
        );
        for w in &wrong {
            println!("   wrong: {w}");
        }
    }
}
