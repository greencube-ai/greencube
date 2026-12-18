//! The long-document reader as the app runs it: one engine, one or more files,
//! the person's request, and the goal the app picked (a study guide, or an
//! answer to what was asked). Prints the reply and how long it took.
//! DIGEST_FIXED_RATIO=1 cuts the material with the old guess of 2 characters
//! per token instead of measuring it with the engine's tokenizer.
//!
//! cargo run --release --example probe_digest -- <engine.gguf> <study|answer> "<request>" <file> [file…]

use app_lib::llm_text::ModelText;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let goal = match args.next().as_deref() {
        Some("answer") => app_lib::study_intake::DigestGoal::AnswerTask,
        _ => app_lib::study_intake::DigestGoal::StudyGuide,
    };
    let task = args.next().expect("request");
    let sources: Vec<app_lib::study_intake::StudySource> = args
        .map(|path| app_lib::study_intake::StudySource {
            name: std::path::Path::new(&path).file_name().unwrap().to_string_lossy().into_owned(),
            text: std::fs::read_to_string(&path).expect("file"),
        })
        .collect();
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    let ctx = 4_096;
    let chars_per_token = if std::env::var("DIGEST_FIXED_RATIO").is_ok_and(|value| value == "1") {
        2.0
    } else {
        app_lib::study_intake::chars_per_token(&sources, |text| {
            loaded.model.str_to_token(text, app_lib::llm_text::AddBos::Never).map(|t| t.len()).unwrap_or(0)
        })
    };
    // DIGEST_NO_PASSAGES=1: answer questions from section notes, as before.
    app_lib::study_intake::set_passages_off_for_bench(std::env::var("DIGEST_NO_PASSAGES").is_ok_and(|value| value == "1"));
    // DIGEST_FULL_FOLDS=1: folding passes write as much as the guide, as before 2026-11-04.
    app_lib::study_intake::set_full_folds_for_bench(std::env::var("DIGEST_FULL_FOLDS").is_ok_and(|value| value == "1"));
    // DIGEST_FOLD_AS_GUIDE=1: every fold writes a whole guide, as before 2026-11-04.
    app_lib::study_intake::set_fold_as_guide_for_bench(std::env::var("DIGEST_FOLD_AS_GUIDE").is_ok_and(|value| value == "1"));
    let passes = std::cell::Cell::new(0u32);
    let started = Instant::now();
    let generate = |prompt: &str, max_tokens: u32| -> Result<String, String> {
        passes.set(passes.get() + 1);
        // Each pass timed on its own, so the cost of one step shows without a second run.
        let pass_started = Instant::now();
        let out = app_lib::inference::generate_with(loaded.backend, &loaded.model, prompt, max_tokens, ctx).map_err(|e| e.to_string());
        eprintln!("PASS {} max {} took {:.1} s wrote {} chars", passes.get(), max_tokens, pass_started.elapsed().as_secs_f64(), out.as_ref().map(|s| s.len()).unwrap_or(0));
        out
    };
    match app_lib::study_intake::build_digest_measured(&sources, &task, goal, &model_path, ctx, chars_per_token, generate, |_| {}) {
        Ok(digest) => println!(
            "{} chunks, {} passes, {:.2} chars/token, {:.0} s\n\n{}",
            digest.chunk_count,
            passes.get(),
            chars_per_token,
            started.elapsed().as_secs_f64(),
            digest.guide_markdown
        ),
        Err(error) => println!("FAILED after {:.0} s: {error}", started.elapsed().as_secs_f64()),
    }
}
