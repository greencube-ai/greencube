//! Which engine writes working code? Twenty small tasks
//! (`scripts/coding-bench/tasks.json`), each answer run against its tests by
//! Node. Tests are checked against known-good answers first:
//! `node scripts/coding-bench/check-reference.cjs`.
//!
//! cargo run --release --example bench_coding -- <engine.gguf> [task-id-filter]
//!
//! Every raw answer is kept in BENCH_OUT (default: the temp folder) so a
//! failure can be read, not guessed at. Time includes any thinking the engine
//! does before answering: the person waits for that too.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SYSTEM: &str = "You are a careful programmer. Answer with the complete code in ONE \
```javascript code block. Plain JavaScript that runs in Node, no imports, no exports, no \
example calls. Keep any explanation to one short sentence.";

#[derive(serde::Deserialize)]
struct Task {
    id: String,
    prompt: String,
    tests: String,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: bench_coding <engine.gguf> [task-id-filter]");
    let filter = args.next();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/coding-bench");
    // BENCH_TASKS=hard reads tasks-hard.json instead.
    let file = match std::env::var("BENCH_TASKS") {
        Ok(set) if !set.is_empty() => format!("tasks-{set}.json"),
        _ => "tasks.json".to_string(),
    };
    let tasks: Vec<Task> =
        serde_json::from_str(&std::fs::read_to_string(root.join(&file)).expect("tasks file")).expect("parse tasks");
    let tasks: Vec<Task> = tasks
        .into_iter()
        .filter(|t| filter.as_deref().is_none_or(|f| t.id.contains(f)))
        .collect();

    let engine_name = Path::new(&model_path).file_stem().unwrap().to_string_lossy().into_owned();
    let out_dir = std::env::var_os("BENCH_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("coding-bench-{engine_name}"));
    std::fs::create_dir_all(&out_dir).unwrap();

    let started = Instant::now();
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    println!(
        "engine {engine_name} loaded in {:.1}s ({}), {} tasks",
        started.elapsed().as_secs_f64(),
        loaded.acceleration.label(),
        tasks.len()
    );

    let mut passed = 0;
    let mut times = Vec::new();
    let mut total_tokens = 0usize;
    for task in &tasks {
        let mut prompt = app_lib::models::render_chat_prompt(Some(&loaded.model), &model_path, SYSTEM, &[], &task.prompt)
            .or_else(|_| app_lib::models::render_chat_prompt(None, &model_path, SYSTEM, &[], &task.prompt))
            .expect("prompt");
        // BENCH_NO_THINK=1: close thinking before the answer, the way Chat does
        // for engines that think by default. Measures what the Code tab would
        // gain or lose by doing the same.
        if std::env::var("BENCH_NO_THINK").is_ok_and(|v| v == "1") && prompt.ends_with("<|im_start|>assistant\n") {
            prompt.push_str("<think>\n\n</think>\n\n");
        }
        let t0 = Instant::now();
        let mut answer = String::new();
        let mut tokens = 0usize;
        let stop = app_lib::inference::generate_streaming(
            loaded.backend,
            &loaded.model,
            &prompt,
            3_072,
            8_192,
            None,
            |piece| {
                tokens += 1;
                answer.push_str(&piece);
                true
            },
        );
        let seconds = t0.elapsed().as_secs_f64();
        times.push(seconds);
        total_tokens += tokens;
        std::fs::write(out_dir.join(format!("{}.md", task.id)), &answer).ok();

        let code = extract_code(&strip_thinking(&answer));
        let verdict = match stop {
            Err(error) => Err(format!("generation failed: {error}")),
            Ok(_) => run_tests(&code, &task.tests, &out_dir.join(format!("{}.cjs", task.id))),
        };
        match &verdict {
            Ok(()) => {
                passed += 1;
                println!("PASS  {:<18} {seconds:>6.1}s {tokens:>5} tok", task.id);
            }
            Err(why) => println!("FAIL  {:<18} {seconds:>6.1}s {tokens:>5} tok  {why}", task.id),
        }
    }

    let mut sorted = times.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let total: f64 = times.iter().sum();
    println!(
        "\nRESULT {engine_name}: {passed}/{} passed, median {median:.1}s per task, total {:.0}s, {:.1} tok/s",
        tasks.len(),
        total,
        total_tokens as f64 / total.max(0.001)
    );
    println!("answers kept in {}", out_dir.display());
}

/// Drop `<think>…</think>` blocks, and everything after an unclosed one.
fn strip_thinking(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<think>") {
        out.push_str(&rest[..start]);
        match rest[start..].find("</think>") {
            Some(end) => rest = &rest[start + end + "</think>".len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The longest fenced code block, or the whole answer if there is none, with
/// ES-module `export` words removed so it runs as a plain script.
fn extract_code(text: &str) -> String {
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("```") {
        let after = &rest[open + 3..];
        let body_start = after.find('\n').map(|i| i + 1).unwrap_or(after.len());
        let body = &after[body_start..];
        match body.find("```") {
            Some(close) => {
                blocks.push(body[..close].to_string());
                rest = &body[close + 3..];
            }
            None => {
                blocks.push(body.to_string());
                break;
            }
        }
    }
    let code = blocks.into_iter().max_by_key(|b| b.len()).unwrap_or_else(|| text.to_string());
    code.lines()
        .map(|line| {
            line.strip_prefix("export default ")
                .or_else(|| line.strip_prefix("export "))
                .unwrap_or(line)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn run_tests(code: &str, tests: &str, file: &Path) -> Result<(), String> {
    std::fs::write(file, format!("{code}\n;const assert = require('node:assert');\n{tests}\n"))
        .map_err(|e| e.to_string())?;
    let mut child = Command::new("node")
        .arg(file)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run node: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if status.success() {
                return Ok(());
            }
            let mut err = String::new();
            use std::io::Read;
            if let Some(mut stderr) = child.stderr.take() {
                let _ = stderr.read_to_string(&mut err);
            }
            let line = err
                .lines()
                .find(|l| l.contains("Error") || l.contains("assert"))
                .unwrap_or("failed")
                .trim()
                .chars()
                .take(110)
                .collect::<String>();
            return Err(line);
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            return Err("timed out (endless loop?)".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
