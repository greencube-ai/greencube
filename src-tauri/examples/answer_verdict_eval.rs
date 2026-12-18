//! Can the embedding model judge a web answer instead of the engine? The
//! engine's verdict (VALID/INVALID after reading the evidence again) costs
//! ~30 s on a CPU. scripts/bench/answer-verdict.json: real answers that are
//! right, and wrong ones of five kinds (a dodge, true facts beside the
//! question, another question's answer, invented facts, a similar name), each
//! with the question and the evidence it was written from. For each: whether
//! the checks that need no model pass, the engine's verdict, and the embedding
//! scores (does the first sentence answer the question; how close the least
//! supported sentence comes to the evidence). Thresholds are chosen from the
//! printed scores, then the same rule is applied to every case.
//!
//! cargo run --release --example answer_verdict_eval -- <engine.gguf>

use std::time::Instant;

#[derive(serde::Deserialize)]
struct Case {
    id: String,
    question: String,
    evidence: String,
    answer: String,
    valid: bool,
    kind: String,
}

fn main() {
    let model_path = std::env::args().nth(1).expect("usage: answer_verdict_eval <engine.gguf>");
    let file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench/answer-verdict.json");
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(file).expect("cases")).expect("parse");
    app_lib::embed_router::start_loading(true);
    let wait = Instant::now();
    while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // CROSS=1: every question against every right answer, by meaning only
    // (no engine): its own answers must match, every other one must not.
    if std::env::var("CROSS").is_ok_and(|v| v == "1") {
        let right: Vec<&Case> = cases.iter().filter(|c| c.valid).collect();
        let mut questions: Vec<&str> = right.iter().map(|c| c.question.as_str()).collect();
        questions.dedup();
        let (mut own, mut other) = (Vec::new(), Vec::new());
        for question in &questions {
            for case in &right {
                let Some(score) = app_lib::commands::opening_match_for_bench(question, &case.answer) else { continue };
                if case.question == *question { own.push((score, case.id.clone())) } else { other.push((score, format!("{question} <- {}", case.id))) }
            }
        }
        own.sort_by(|a, b| a.0.total_cmp(&b.0));
        other.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("own answers: {} pairs, lowest {:.3} ({})", own.len(), own[0].0, own[0].1);
        println!("other questions' answers: {} pairs, highest:", other.len());
        for (score, pair) in other.iter().take(8) {
            println!("  {score:.3}  {pair}");
        }
        return;
    }
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    println!("{:<34} {:<6} {:<5} {:<7} {:>7} {:>9} {:>7} {:>7}", "case", "truth", "gates", "engine", "eng ms", "relevance", "support", "emb ms");
    let mut rows = Vec::new();
    for case in &cases {
        let (gates, verdict, model_ms, scores, embed_ms) = app_lib::commands::answer_checks_for_bench(
            loaded.backend,
            &loaded.model,
            &model_path,
            &case.question,
            &case.evidence,
            &case.answer,
            4_096,
        );
        let (relevance, support) = scores.unwrap_or((f32::NAN, f32::NAN));
        println!(
            "{:<34} {:<6} {:<5} {:<7} {:>7} {:>9.3} {:>7.3} {:>7}",
            case.id,
            if case.valid { "valid" } else { "wrong" },
            if gates { "pass" } else { "fail" },
            match verdict { Some(true) => "VALID", Some(false) => "INVALID", None => "-" },
            model_ms,
            relevance,
            support,
            embed_ms
        );
        rows.push((case, gates, verdict, relevance, support, model_ms, embed_ms));
    }
    // What reaches each check in the app: only answers the model-free checks
    // passed. Right = accepts a valid answer, rejects a wrong one.
    let reached: Vec<_> = rows.iter().filter(|r| r.1).collect();
    let engine_right = reached.iter().filter(|r| r.2 == Some(r.0.valid)).count();
    println!("\nReach a verdict (model-free checks passed): {} of {}", reached.len(), rows.len());
    println!("Engine verdict right on them: {engine_right} of {}", reached.len());
    let mut best = (0usize, 0.0f32, 0.0f32);
    for r_cut in (30..=80).map(|i| i as f32 / 100.0) {
        for s_cut in (30..=90).map(|i| i as f32 / 100.0) {
            let right = reached.iter().filter(|r| (r.3 >= r_cut && r.4 >= s_cut) == r.0.valid).count();
            if right > best.0 {
                best = (right, r_cut, s_cut);
            }
        }
    }
    println!(
        "Embedding rule right on them, best cut (relevance >= {:.2}, support >= {:.2}): {} of {} (chosen on these same cases: optimistic)",
        best.1, best.2, best.0, reached.len()
    );
    for kind in ["good", "dodge", "beside the question", "wrong subject", "invented", "similar name"] {
        let of_kind: Vec<_> = reached.iter().filter(|r| r.0.kind == kind).collect();
        let engine = of_kind.iter().filter(|r| r.2 == Some(r.0.valid)).count();
        let embed = of_kind.iter().filter(|r| (r.3 >= best.1 && r.4 >= best.2) == r.0.valid).count();
        let all_kind = rows.iter().filter(|r| r.0.kind == kind).count();
        println!("  {kind:<20} reach {:>2} of {:>2}   engine right {engine:>2}   embedding right {embed:>2}", of_kind.len(), all_kind);
    }
    let mean = |f: &dyn Fn(&&(&Case, bool, Option<bool>, f32, f32, u128, u128)) -> u128| {
        rows.iter().map(|r| f(&r)).sum::<u128>() / rows.len().max(1) as u128
    };
    println!("Mean time: engine {} ms, embedding {} ms", mean(&|r| r.5), mean(&|r| r.6));
}
