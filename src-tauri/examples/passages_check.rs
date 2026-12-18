//! Which passages of a long file reach the engine for each question, by words only and
//! by words and meaning. passages_check <cases.json> <text dir> > out.jsonl
//! Each line: {"id", "mode": "words"|"meaning", "ms", "passages"}.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cases: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("cases")).expect("json");
    let dir = std::path::Path::new(&args[1]);
    let budget = 6_000;
    let run = |mode: &str| {
        for case in &cases {
            let file = case["file"].as_str().unwrap_or("");
            let Ok(text) = std::fs::read_to_string(dir.join(format!("{file}.txt"))) else { continue };
            let task = case["q"].as_str().unwrap_or("");
            let chunks = vec![(file.to_string(), 0u32, text)];
            let started = std::time::Instant::now();
            let passages = app_lib::study_intake::select_passages(&chunks, task, budget).unwrap_or_default();
            println!("{}", serde_json::json!({"id": case["id"], "mode": mode, "ms": started.elapsed().as_millis() as u64, "passages": passages}));
        }
    };
    run("words");
    app_lib::embed_router::start_loading(true);
    let wait = std::time::Instant::now();
    while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 120 {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    eprintln!("embedder ready: {}", app_lib::embed_router::ready());
    run("meaning");
}
