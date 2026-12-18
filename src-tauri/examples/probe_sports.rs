//! Sports questions straight through the sports sources, no engine: which
//! source answered, what it said, how long it took.
//!
//! probe_sports <questions.json>   (a list of {"prompt": ...})

fn main() {
    let path = std::env::args().nth(1).expect("questions");
    let items: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (mut answered, total) = (0, items.len());
    for item in &items {
        let q = item["prompt"].as_str().unwrap();
        let started = std::time::Instant::now();
        match app_lib::sports::lookup(q) {
            Some(found) => {
                answered += 1;
                println!("OK  {:>5.1}s [{}] {q}\n      {}", started.elapsed().as_secs_f64(), found.source, found.facts.iter().map(|f| f.snippet.as_str()).collect::<Vec<_>>().join(" | "));
            }
            None => println!("--  {:>5.1}s {q}  (kind: {:?})", started.elapsed().as_secs_f64(), app_lib::sports::ask_kind(q)),
        }
    }
    println!("\n{answered}/{total} answered from sports data");
}
