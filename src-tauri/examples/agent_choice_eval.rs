//! How well the agent picks the action a message asks for: code alone, then the engine's forced
//! choice when the code is unsure. `cargo run --release --example agent_choice_eval --
//! <engine.gguf> <set.json> [code-only]`. The set: [{"id","text","expect"}] with expect one of
//! play/pause/next/previous/volume_up/volume_down/none.

fn short(id: &str, form: &serde_json::Value) -> String {
    match id {
        "media.volume" if form["direction"] == "down" => "volume_down".into(),
        "media.volume" => "volume_up".into(),
        other => other.trim_start_matches("media.").to_string(),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let set = args.next().expect("set");
    let code_only = args.next().is_some_and(|a| a == "code-only");
    let items: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&set).unwrap()).unwrap();
    let loaded = (!code_only).then(|| app_lib::runtime::load_model(&model_path).expect("load"));
    let connectors = app_lib::agent_core::connectors();
    let (mut right, mut false_acts, mut missed, mut engine_calls) = (0, 0, 0, 0);
    let mut engine_secs = 0.0;
    for item in &items {
        let text = item["text"].as_str().unwrap();
        let expect = item["expect"].as_str().unwrap();
        let mut how = "code";
        let got = match app_lib::agent_core::plan_in_code(text) {
            Some((action, form)) => short(&action.id, &form),
            None => {
                let candidates = app_lib::agent_core::maybe_asks(text);
                match (&loaded, candidates.is_empty()) {
                    (Some(loaded), false) => {
                        how = "engine";
                        engine_calls += 1;
                        let prompt = app_lib::commands::single_turn_prompt_for_bench(&app_lib::agent_core::choice_system(&candidates), text, &model_path, &loaded.model);
                        let started = std::time::Instant::now();
                        let said = app_lib::inference::generate_form(loaded.backend, &loaded.model, &prompt, 2_048, &app_lib::agent_core::choice_grammar(&candidates), 16).unwrap_or_default();
                        engine_secs += started.elapsed().as_secs_f64();
                        let id = said.trim().trim_matches('"').to_string();
                        if id == "none" || id.is_empty() {
                            "none".to_string()
                        } else {
                            let action = candidates.iter().find(|a| a.id == id).cloned();
                            let connector = action.as_ref().and_then(|a| connectors.iter().find(|c| c.id() == a.connector));
                            match (action, connector) {
                                (Some(action), Some(connector)) => connector.fill_in_code(&action.id, text).map(|form| short(&action.id, &form)).unwrap_or_else(|| "none".into()),
                                _ => "none".into(),
                            }
                        }
                    }
                    _ => "none".to_string(),
                }
            }
        };
        let ok = got == expect;
        if ok {
            right += 1;
        } else if expect == "none" {
            false_acts += 1;
        } else {
            missed += 1;
        }
        println!("{} {:4} {:6} expect={:12} got={:12} | {}", item["id"].as_str().unwrap_or(""), if ok { "ok" } else { "MISS" }, how, expect, got, text);
    }
    println!(
        "RESULT {right}/{} right | acted when not asked: {false_acts} | missed: {missed} | engine asked {engine_calls} times, {:.2} s each",
        items.len(),
        if engine_calls > 0 { engine_secs / engine_calls as f64 } else { 0.0 }
    );
}
