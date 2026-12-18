//! What a bigger conversation window costs on THIS machine, per engine: memory
//! taken, reading and writing speed, at 4k / 8k / 16k / 32k tokens, each with a
//! prompt that fills most of the window (code, as the Code tab sends). Each size
//! runs in a fresh process so memory starts clean.
//!
//! Why (11-11): the Code tab ran a 24-minute build in a 4,096-token window on a
//! laptop whose graphics share system memory; the last round was cut at the limit
//! and the build failed. The window is sized from free RAM at load time; this
//! measures what a bigger one really costs before changing that.
//!
//! window_sweep <engine.gguf> [<engine.gguf> …]
//! Needs a build with --features vulkan to use the card.

use std::io::Write;
use std::process::Command;
use std::time::Instant;

const SIZES: &[u32] = &[4_096, 8_192, 16_384, 32_768];

const CODE: &str = r#"function renderTodoList(items, container) {
  container.innerHTML = '';
  for (const item of items) {
    const row = document.createElement('li');
    row.className = item.done ? 'todo done' : 'todo';
    row.textContent = item.title;
    row.addEventListener('click', () => { item.done = !item.done; renderTodoList(items, container); });
    container.appendChild(row);
  }
}
"#;

fn process_mb() -> f64 {
    let mut sys = sysinfo::System::new();
    let pid = sysinfo::Pid::from_u32(std::process::id());
    sys.refresh_process(pid);
    sys.process(pid).map(|p| p.memory() as f64 / 1_048_576.0).unwrap_or(0.0)
}

fn free_mb() -> f64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.available_memory() as f64 / 1_048_576.0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--one") {
        one(&args[1], args[2].parse().unwrap_or(4_096));
        return;
    }
    let exe = std::env::current_exe().expect("own path");
    let out_path = std::env::temp_dir().join("greencube-window-sweep.txt");
    let mut out = std::fs::File::create(&out_path).expect("results file");
    for engine in &args {
        for size in SIZES {
            let started = Instant::now();
            let output = Command::new(&exe).args(["--one", engine, &size.to_string()]).output();
            let line = match output {
                Ok(o) => {
                    let text = String::from_utf8_lossy(&o.stdout).to_string();
                    let main = text.lines().filter(|l| l.starts_with("RESULT ")).last().unwrap_or("RESULT no result (crashed or out of memory)").to_string();
                    let extra = text.lines().filter(|l| l.starts_with("RESULT2")).last().unwrap_or("").replace("RESULT2 ", "");
                    format!("{main} {extra}")
                }
                Err(e) => format!("RESULT could not start: {e}"),
            };
            let name = std::path::Path::new(engine).file_name().and_then(|n| n.to_str()).unwrap_or(engine);
            let row = format!("{name} window={size} {line} ({:.0}s)", started.elapsed().as_secs_f64());
            println!("{row}");
            writeln!(out, "{row}").ok();
        }
    }
    println!("results: {}", out_path.display());
}

fn one(engine: &str, size: u32) {
    let free_before = free_mb();
    let loaded = match app_lib::runtime::load_model(engine) {
        Ok(loaded) => loaded,
        Err(error) => {
            println!("RESULT load failed: {error}");
            return;
        }
    };
    let after_load = process_mb();
    // Fill about 70% of the window with code, as a long Code-tab round does.
    let target_chars = (size as usize * 70 / 100) * 3;
    let mut text = String::from("Here is my project so far:\n\n");
    while text.len() < target_chars {
        text.push_str(CODE);
    }
    text.push_str("\nAdd a button that clears the finished items. Reply with only the changed function.");
    let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, engine, &text, size);
    let t1 = Instant::now();
    let mut first = None;
    let mut tokens = 0usize;
    let mut peak = after_load;
    let result = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 256, size, None, |_| {
        if first.is_none() {
            first = Some(t1.elapsed().as_secs_f64());
            peak = peak.max(process_mb());
        }
        tokens += 1;
        true
    });
    let total_s = t1.elapsed().as_secs_f64();
    if let Err(error) = result {
        println!("RESULT generation failed after {total_s:.0}s: {error}");
        return;
    }
    peak = peak.max(process_mb());
    let read_s = first.unwrap_or(total_s);
    let read_tokens = app_lib::inference::last_tokens_read();
    let (engine_recall, chat_recall) = recall(&loaded, engine, size);
    println!(
        "RESULT prompt={read_tokens}tok read={:.0}tok/s write={:.1}tok/s first_word={read_s:.1}s mem_after_load={after_load:.0}MB mem_peak={peak:.0}MB window_cost={:.0}MB free_before={free_before:.0}MB free_after={:.0}MB on={}",
        read_tokens as f64 / read_s.max(0.001),
        tokens.saturating_sub(1) as f64 / (total_s - read_s).max(0.001),
        peak - after_load,
        free_mb(),
        loaded.acceleration.label(),
    );
    println!("RESULT2 recall_engine={engine_recall} recall_chat={chat_recall}");
    std::io::stdout().flush().ok();
}

const FACT: &str = "Before anything else: my project is called BLUEFINCH and its launch code is 7391. Remember both, I will ask later.";
const ASK: &str = "What is my project called and what is its launch code? Answer in one line.";

/// Whether a fact said at the very start is still known at the end of a long
/// prompt: once in one message (the engine's own memory), once in the first turn
/// of a long conversation built the app's way (what the app keeps of the history).
fn recall(loaded: &app_lib::runtime::LoadedLlama, engine: &str, size: u32) -> (String, String) {
    let target_chars = (size as usize * 70 / 100) * 3;
    let answer_has = |answer: &str| {
        let a = answer.to_uppercase();
        match (a.contains("BLUEFINCH"), a.contains("7391")) {
            (true, true) => "both",
            (true, false) => "name-only",
            (false, true) => "code-only",
            _ => "lost",
        }
        .to_string()
    };
    let ask = |prompt: &str| -> String {
        let mut out = String::new();
        let _ = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, prompt, 40, size, None, |t| {
            out.push_str(&t);
            true
        });
        out
    };
    // 1. One long message.
    let mut text = format!("{FACT}

Here is my project so far:

");
    while text.len() < target_chars {
        text.push_str(CODE);
    }
    text.push_str(&format!("
{ASK}"));
    let engine_answer = ask(&app_lib::commands::chat_prompt_for_bench(&loaded.model, engine, &text, size));
    // 2. The fact in the first turn of a long conversation.
    let mut history: Vec<(String, String)> = vec![("user".to_string(), FACT.to_string()), ("assistant".to_string(), "Got it, I will remember both.".to_string())];
    let mut used = FACT.len();
    let mut turn = 0;
    while used < target_chars {
        turn += 1;
        let question = format!("Step {turn}: here is the next part of my code, check it.
{CODE}{CODE}");
        let reply = format!("Step {turn} looks fine: the function renders each item and toggles it when clicked.");
        used += question.len() + reply.len();
        history.push(("user".to_string(), question));
        history.push(("assistant".to_string(), reply));
    }
    let chat_answer = ask(&app_lib::commands::chat_prompt_for_bench_with_history(&loaded.model, engine, &history, ASK, size));
    (
        format!("{}({} turns)", answer_has(&engine_answer), 1),
        format!("{}({} turns)", answer_has(&chat_answer), turn + 1),
    )
}
