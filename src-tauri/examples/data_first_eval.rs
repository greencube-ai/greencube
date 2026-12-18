//! Data first: a question of one piece that a data source answers is answered
//! from it as typed, with no searches written (`data_first_for_bench`). What
//! does each source give for the held-out questions of those kinds
//! (scripts/routing/kind-heldout.tsv) and a friend's typed questions? Read
//! the subjects: a source answering about the wrong team or company is the
//! risk. Needs the internet.
//!
//! cargo run --release --example data_first_eval      (TIER=seed: no router)

fn main() {
    // TIER=seed: as on a Seed machine, with no embedding router (the word
    // lists decide the kind).
    if std::env::var("TIER").as_deref() != Ok("seed") {
        app_lib::embed_router::start_loading(true);
        let wait = std::time::Instant::now();
        while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/routing/kind-heldout.tsv");
    let mut questions: Vec<String> = std::fs::read_to_string(file)
        .expect("held-out")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut parts = l.splitn(3, '\t');
            let kind = parts.next()?;
            parts.next()?;
            ["SPORTS", "MARKET", "WEATHER", "OFFICE"].contains(&kind).then(|| parts.next().unwrap_or("").to_string())
        })
        .collect();
    // A named day and the day after tomorrow, which were answered with
    // today's weather (2026-10-11).
    for q in ["¿Va a hacer sol el sábado en Málaga?", "will it rain on Wednesday in London", "¿lloverá el jueves en Valencia?",
              "qué tiempo hará pasado mañana en Sevilla", "weather in Rome on friday", "météo à Lyon mardi"] {
        questions.push(q.to_string());
    }
    // A friend's session, typed as typed (2026-10-09).
    for q in ["com va el amdrid en la liga", "tell me about nvdias stock price", "tesla strock price", "sive stock price", "tell me nbas standing", "apple stock price"] {
        questions.push(q.to_string());
    }
    let (mut answered, mut skipped) = (0, 0);
    for q in &questions {
        let started = std::time::Instant::now();
        match app_lib::commands::data_first_for_bench(q) {
            Some((note, title, snippet)) => {
                answered += 1;
                println!("DATA {:5.1}s  {q}\n       {note}\n       {title} | {}", started.elapsed().as_secs_f64(), snippet.chars().take(160).collect::<String>());
            }
            None => {
                skipped += 1;
                println!("--   {:5.1}s  {q}", started.elapsed().as_secs_f64());
            }
        }
    }
    println!("\n{answered} answered from data, {skipped} go on to written searches");
}
