//! Can the engine itself tell a slide point that only says its fact from one that adds a claim?
//! deck_judge_eval <engine.gguf> <pairs.tsv>   (label \t fact \t point; "good" or "filler")
//! Prints each verdict and how many filler points it would drop, and how many good ones.

fn main() {
    let model_path = std::env::args().nth(1).expect("engine");
    let path = std::env::args().nth(2).expect("pairs.tsv");
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let system = "You check slide points against the facts they were written from. Answer with one word: YES if every claim in the point is in the facts, NO if the point adds anything the facts do not say.";
    let (mut filler, mut filler_caught, mut good, mut good_dropped) = (0, 0, 0, 0);
    let started = std::time::Instant::now();
    for line in std::fs::read_to_string(path).expect("read").lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 3 {
            continue;
        }
        let prompt = format!("Facts: {}\nSlide point: {}", parts[1], parts[2]);
        let said = app_lib::commands::engine_short_answer_for_bench(loaded.backend, &loaded.model, &model_path, system, &prompt);
        let no = said.to_uppercase().starts_with("NO");
        if parts[0] == "filler" {
            filler += 1;
            filler_caught += no as u32;
        } else {
            good += 1;
            good_dropped += no as u32;
        }
        println!("{:<7} {:<4} {}", parts[0], said.split_whitespace().next().unwrap_or("-"), parts[2].chars().take(90).collect::<String>());
    }
    println!("SUMMARY filler dropped {filler_caught}/{filler} | good dropped {good_dropped}/{good} | {} ms each", started.elapsed().as_millis() / (filler + good).max(1) as u128);
}
