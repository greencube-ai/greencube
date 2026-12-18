//! Do the search pages answer from THIS connection? Each engine the app reads
//! (You.com, Bing, DuckDuckGo, Yahoo, Brave, Wikipedia) is asked the same everyday
//! questions the way the app asks them (`search_engine_for_bench`), one
//! question every few seconds per engine as a person would, all engines at
//! once. Per engine: answered, junk (every result about something else),
//! empty, failed (refused, a bot check, an error), and how long it took.
//!
//! From a cloud server every engine refused (2026-10-12); a friend's log from
//! home had Bing answer 29 of 29 and Brave 0 of 22. This tells which it is on a
//! given computer. No engine model needed; about two minutes.
//!
//! cargo run --release --example search_health
//!
//! Writes the same table to search-health.txt, to send along. The questions
//! are fixed test questions: nothing of anyone's own is sent or saved.

use std::time::Duration;

const ENGINES: &[&str] = &["youcom", "bing", "duckduckgo", "yahoo", "brave", "wikipedia"];

/// Everyday web questions, English and Spanish, typed the way people type.
const QUESTIONS: &[&str] = &[
    "latest news on the trump administration",
    "fifa world ranking",
    "sivers semiconductors",
    "when did the berlin wall fall",
    "what is CRISPR",
    "¿qué altura tiene el Teide?",
    "best budget laptop 2026",
    "how to make sourdough bread",
    "who won the last champions league final",
    "airbus latest news",
    "noticias de inditex",
    "real madrid next match",
    "python list comprehension example",
    "symptoms of vitamin d deficiency",
    "nba standings",
    "nvidia earnings expectations",
    "population of valencia spain",
    "mejores restaurantes en valencia",
    "openai latest model",
    "how long to boil an egg",
];

/// Between two questions to one engine: a person, not a burst.
const PAUSE: Duration = Duration::from_secs(4);

fn main() {
    println!("Asking {} engines {} questions each, one every {} s per engine...\n", ENGINES.len(), QUESTIONS.len(), PAUSE.as_secs());
    let handles: Vec<_> = ENGINES
        .iter()
        .map(|engine| {
            std::thread::spawn(move || {
                QUESTIONS
                    .iter()
                    .enumerate()
                    .map(|(index, question)| {
                        if index > 0 {
                            std::thread::sleep(PAUSE);
                        }
                        let result = app_lib::commands::search_engine_for_bench(engine, question);
                        if std::env::var("VERBOSE").is_ok_and(|v| v == "1") {
                            eprintln!("{engine:<10} {:<6} {:>2}/{:<2} {:>5} ms  {question}  {}", result.0, result.1, result.2, result.3, result.4);
                        }
                        (*question, result)
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let runs: Vec<(&str, Vec<_>)> = ENGINES.iter().copied().zip(handles.into_iter().map(|h| h.join().unwrap_or_default())).collect();

    let mut report = String::new();
    report.push_str(&format!(
        "GreenCube search health, {} {}, version {}\n\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        env!("CARGO_PKG_VERSION")
    ));
    report.push_str(&format!("{:<11} {:>8} {:>6} {:>6} {:>7}   {:>9}\n", "engine", "answered", "junk", "empty", "failed", "median ms"));
    for (engine, results) in &runs {
        let count = |what: &str| results.iter().filter(|(_, r)| r.0 == what).count();
        let mut times: Vec<u128> = results.iter().map(|(_, r)| r.3).collect();
        times.sort_unstable();
        let median = times.get(times.len() / 2).copied().unwrap_or(0);
        report.push_str(&format!(
            "{:<11} {:>5}/{:<2} {:>6} {:>6} {:>7}   {:>9}\n",
            engine,
            count("ok"),
            results.len(),
            count("junk"),
            count("empty"),
            count("failed"),
            median
        ));
    }
    report.push_str("\nWhy they failed (each reason once):\n");
    for (engine, results) in &runs {
        let mut reasons: Vec<&str> = results.iter().filter(|(_, r)| r.0 == "failed").map(|(_, r)| r.4.as_str()).collect();
        reasons.sort_unstable();
        reasons.dedup();
        for reason in reasons {
            report.push_str(&format!("  {engine}: {reason}\n"));
        }
    }
    report.push_str("\nJunk (results about something else):\n");
    for (engine, results) in &runs {
        for (question, _) in results.iter().filter(|(_, r)| r.0 == "junk") {
            report.push_str(&format!("  {engine}: {question}\n"));
        }
    }
    println!("{report}");
    match std::fs::write("search-health.txt", &report) {
        Ok(()) => println!("Saved to search-health.txt"),
        Err(error) => println!("Could not save search-health.txt: {error}"),
    }
}
