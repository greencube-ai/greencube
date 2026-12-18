//! Does the artifact grammar work now that tokens are accepted once?
//!
//! Runs the chat's real generation path (`inference::generate_streaming`) with
//! the artifact grammar on and off, on requests that should make a card and one
//! that should not, and checks what came out: is there a complete
//! `<greencube_artifact>…</greencube_artifact>`, and does its JSON parse?
//!
//! cargo run --release --example probe_artifact_grammar -- C:\models\<engine>.gguf

use std::time::Instant;

const REQUESTS: &[&str] = &[
    "Make me 6 flashcards about the water cycle.",
    "Give me a 4-question quiz on the French Revolution.",
    "Make a table comparing mitosis and meiosis.",
    "hazme 5 tarjetas de estudio sobre la fotosíntesis",
    "What is photosynthesis? Two sentences please.",
];

fn main() {
    let model_path = std::env::args().nth(1).expect("usage: probe_artifact_grammar <model.gguf>");
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let system = format!(
        "You are GreenCube, a helpful assistant that runs on the user's own computer.{}",
        app_lib::commands::GENERAL_ARTIFACT_BLOCK
    );
    eprintln!("loaded {model_path} ({})", loaded.acceleration.label());

    // A second argument "on" skips the grammar-off pass.
    let passes: &[bool] = if std::env::args().nth(2).as_deref() == Some("on") { &[true] } else { &[false, true] };
    for &grammar_on in passes {
        app_lib::inference::set_artifact_grammar_enabled(grammar_on);
        println!("\n===== grammar {} =====", if grammar_on { "ON" } else { "off" });
        for request in REQUESTS {
            // As the chat does: the model's own template, else GreenCube's.
            let prompt = app_lib::models::render_chat_prompt(Some(&loaded.model), &model_path, &system, &[], request)
                .or_else(|_| app_lib::models::render_chat_prompt(None, &model_path, &system, &[], request))
                .expect("prompt");
            let started = Instant::now();
            let mut out = String::new();
            let stop = app_lib::inference::generate_streaming(
                loaded.backend,
                &loaded.model,
                &prompt,
                1_500,
                8_192,
                Some(app_lib::inference::ARTIFACT_GRAMMAR),
                |token| {
                    out.push_str(&token);
                    true
                },
            );
            let seconds = started.elapsed().as_secs_f64();
            println!("\n--- {request}  [{seconds:.1}s, {:?}]", stop.as_ref().map_err(|e| e.to_string()));
            println!("{}", verdict(&out));
            let shown: String = out.chars().take(700).collect();
            println!("{shown}{}", if out.chars().count() > 700 { " …" } else { "" });
        }
    }
}

fn verdict(out: &str) -> String {
    let Some(open) = out.find("<greencube_artifact>") else {
        return "VERDICT: no artifact (plain reply)".to_string();
    };
    let body = &out[open + "<greencube_artifact>".len()..];
    let Some(close) = body.find("</greencube_artifact>") else {
        return "VERDICT: artifact NOT CLOSED".to_string();
    };
    match serde_json::from_str::<serde_json::Value>(&body[..close]) {
        Ok(value) => format!(
            "VERDICT: artifact OK, type {}",
            value.get("type").and_then(|t| t.as_str()).unwrap_or("?")
        ),
        Err(error) => format!("VERDICT: artifact JSON BROKEN ({error})"),
    }
}
