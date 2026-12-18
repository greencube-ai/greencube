//! Does a web answer read well? The engine writes answers from fixed evidence
//! (scripts/bench/answer-format.json, modelled on a friend's questions,
//! 2026-10-09), exactly as chat writes and cleans them
//! (`web_answer_for_bench`), and each is checked for what made those answers
//! hard to read: an opening about "the evidence", the answer buried in one long
//! paragraph, several facts with no list. Read the answers too: these checks
//! are not a judge of whether the answer is right.
//!
//! cargo run --release --example format_eval -- <engine.gguf> [id-filter]

#[derive(serde::Deserialize)]
struct Case {
    id: String,
    question: String,
    evidence: String,
    facts: Vec<String>,
}

const WINDOW: u32 = 4_096;

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: format_eval <engine.gguf> [id-filter]");
    let filter = args.next();
    let file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/bench/answer-format.json");
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(file).expect("cases")).expect("parse");
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");

    let mut passed = 0;
    let total = cases.iter().filter(|c| filter.as_deref().is_none_or(|f| c.id.contains(f))).count();
    for case in cases.iter().filter(|c| filter.as_deref().is_none_or(|f| c.id.contains(f))) {
        let answer = app_lib::commands::web_answer_for_bench(
            loaded.backend,
            &loaded.model,
            &model_path,
            &case.question,
            &case.evidence,
            WINDOW,
        );
        let lower = answer.to_lowercase();
        let first_line = answer.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_lowercase();
        let mut problems = Vec::new();
        let describes = ["the evidence", "evidence ", "according to the", "based on the", "the sources", "the search",
            "la evidencia", "según la", "según las", "las fuentes", "los resultados"];
        if describes.iter().any(|d| first_line.starts_with(d)) {
            problems.push("opens by describing the evidence".to_string());
        }
        if ["the evidence", "la evidencia", "las fuentes", "the sources", "the search results"].iter().any(|d| lower.contains(d)) {
            problems.push("talks about the evidence".to_string());
        }
        // A bullet that is a bare word or name says nothing ("- Iran").
        let bare: Vec<&str> = answer
            .lines()
            .filter_map(|l| l.trim_start().strip_prefix("- "))
            .filter(|item| {
                // No word at all ("- 1."), or a few words with no figure.
                !item.chars().any(char::is_alphabetic)
                    || (item.split_whitespace().count() <= 3 && !item.chars().any(|c| c.is_ascii_digit()))
            })
            .collect();
        if !bare.is_empty() {
            problems.push(format!("{} bare bullet(s), e.g. \"{}\"", bare.len(), bare[0]));
        }
        if first_line.split_whitespace().count() > 40 {
            problems.push(format!("first line is {} words", first_line.split_whitespace().count()));
        }
        let longest = answer
            .split("\n\n")
            .map(|block| if block.lines().all(|l| l.trim_start().starts_with("- ")) { 0 } else { block.split_whitespace().count() })
            .max()
            .unwrap_or(0);
        if longest > 60 {
            problems.push(format!("a {longest}-word paragraph"));
        }
        // Several facts in prose, not a list: more than three sentences.
        let sentences = answer.matches(". ").count() + 1;
        if !answer.lines().any(|l| l.trim_start().starts_with("- ")) && sentences > 3 {
            problems.push("several facts and no list".to_string());
        }
        for fact in &case.facts {
            if !fact.split('|').any(|f| lower.contains(&f.to_lowercase())) {
                problems.push(format!("missing {fact}"));
            }
        }
        if problems.is_empty() {
            passed += 1;
        }
        println!("{} {:<16} {}", if problems.is_empty() { "PASS" } else { "FAIL" }, case.id, case.question);
        for problem in &problems {
            println!("       - {problem}");
        }
        println!("{}\n", answer.lines().map(|l| format!("       | {l}")).collect::<Vec<_>>().join("\n"));
    }
    println!("{passed} / {total} read well");
}
