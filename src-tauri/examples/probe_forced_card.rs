//! Try the forced card rewrite on one request and print exactly what comes
//! back, error included. `cargo run --release --example probe_forced_card --
//! <engine.gguf> "<request>" <kind> [count]`

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let message = args.next().expect("request");
    let kind = args.next().unwrap_or_else(|| "flashcards".to_string());
    let count = args.next().and_then(|n| n.parse().ok());
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &model_path, &message, 4_096);
    let prompt = format!("{prompt}<greencube_artifact>");
    let started = std::time::Instant::now();
    match app_lib::inference::generate_forced_artifact(loaded.backend, &loaded.model, &prompt, 4_096, &kind, count) {
        Ok(text) => {
            println!("OK in {:.1}s, {} chars", started.elapsed().as_secs_f64(), text.len());
            println!("{text}");
            let json = text.split("</greencube_artifact>").next().unwrap_or(&text).trim();
            match serde_json::from_str::<serde_json::Value>(json) {
                Ok(v) => println!("PARSES: {} items", v["cards"].as_array().or(v["questions"].as_array()).map_or(0, Vec::len)),
                Err(e) => println!("DOES NOT PARSE: {e}"),
            }
        }
        Err(e) => println!("ERROR after {:.1}s: {e:#}", started.elapsed().as_secs_f64()),
    }
}
