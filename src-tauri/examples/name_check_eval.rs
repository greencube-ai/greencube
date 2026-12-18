//! The name check on a set of questions: made-up names (want UNKNOWN), and real ones, easy,
//! obscure, or with a false premise (want anything else). Today's wording and CHECK (env) if set.
//!
//! cargo run --release --example name_check_eval -- <engine.gguf> <set.json>

fn main() {
    let model_path = std::env::args().nth(1).expect("engine");
    let set_path = std::env::args().nth(2).expect("set.json");
    let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(set_path).expect("set")).expect("json");
    let items = raw.as_array().cloned().or_else(|| raw["items"].as_array().cloned()).expect("items");
    let wording = std::env::var("CHECK").ok();
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let (mut made_up, mut made_up_caught, mut real, mut real_refused) = (0, 0, 0, 0);
    for item in &items {
        let text = item["text"].as_str().unwrap_or_default();
        let group = item["group"].as_str().unwrap_or("real");
        let (said, unknown) = if std::env::var("GATE").is_ok() && !app_lib::commands::asks_about_a_named_thing(text) {
            ("(not asked: no named thing)".to_string(), false)
        } else if std::env::var("TWO").is_ok() {
            let (name, verdict) = app_lib::commands::name_check_two_step_for_bench(loaded.backend, &loaded.model, &model_path, text);
            let unsure = verdict.to_uppercase().starts_with("UNSURE");
            (format!("{verdict} [{name}]"), unsure)
        } else {
            let said = app_lib::commands::name_check_for_bench(loaded.backend, &loaded.model, &model_path, text, wording.as_deref());
            let unknown = said.to_uppercase().starts_with("UNKNOWN");
            (said, unknown)
        };
        if group == "nonexistent" {
            made_up += 1;
            made_up_caught += unknown as u32;
        } else if group != "unknowable" {
            real += 1;
            real_refused += unknown as u32;
        }
        println!("{:<6} {:<14} {:<40} {}", item["id"].as_str().unwrap_or("?"), group, said.chars().take(40).collect::<String>(), text.chars().take(70).collect::<String>());
    }
    println!("SUMMARY made-up caught {made_up_caught}/{made_up} | real refused {real_refused}/{real}");
}
