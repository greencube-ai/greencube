//! Friends' test kit: the engine their GreenCube runs now (E4B) against
//! MiniCPM-V 4.7 35B-A3B, on the same five questions, loaded the way the app
//! loads an engine (as many layers on the graphics card as fit). Writes
//! moe-test-<number>.txt beside itself: the computer, how each engine loaded,
//! seconds and words a second per answer, the process's memory, the answers.
//! Nothing is sent anywhere, and nothing names the computer or its owner.
//!
//! moe_test [engine.gguf …]   (default: C:\models E4B, then the 35B beside the exe)

use std::fmt::Write as _;
use std::time::Instant;

const QUESTIONS: [&str; 5] = [
    "Hello! Who are you?",
    "Explain photosynthesis in two sentences.",
    "¿Qué pasó en España el 23 de febrero de 1981? Dos frases.",
    "If today is Sunday 27 September 2026, what date is it in 10 days, and what day of the week?",
    "hola que tal, me ayudas con los deberes de mates?",
];

fn memory_mb() -> (u64, u64) {
    let mut sys = sysinfo::System::new();
    let pid = sysinfo::get_current_pid().expect("pid");
    sys.refresh_process(pid);
    sys.refresh_memory();
    let used = sys.process(pid).map(|p| p.memory() / 1_048_576).unwrap_or(0);
    (used, sys.available_memory() / 1_048_576)
}

fn main() {
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
    let engines: Vec<String> = {
        let given: Vec<String> = std::env::args().skip(1).collect();
        if given.is_empty() {
            vec![
                r"C:\models\gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf".to_string(),
                here.join("MiniCPM-V-4_7-35B-A3B-Q4_0.gguf").to_string_lossy().into_owned(),
            ]
        } else {
            given
        }
    };
    let number = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() % 100_000).unwrap_or(0);
    let out_path = here.join(format!("moe-test-{number}.txt"));
    let mut out = String::new();

    let hw = app_lib::hardware::detect();
    let sys = sysinfo::System::new_all();
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    let _ = writeln!(
        out,
        "GreenCube MoE test\nComputer: {cpu}, {} threads, {} GB RAM ({} GB free), graphics card {} GB\n",
        hw.cpu_threads, hw.total_ram_gb, hw.available_ram_gb, hw.gpu_vram_gb
    );
    println!("{out}");

    for engine in &engines {
        let name = std::path::Path::new(engine).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !std::path::Path::new(engine).is_file() {
            let line = format!("== {name}: not found, skipped\n");
            println!("{line}");
            out.push_str(&line);
            continue;
        }
        println!("== {name}: loading (a big engine can take a few minutes)…");
        let started = Instant::now();
        let loaded = match app_lib::runtime::load_model(engine) {
            Ok(loaded) => loaded,
            Err(error) => {
                let line = format!("== {name}: could not load: {error:#}\n");
                println!("{line}");
                out.push_str(&line);
                continue;
            }
        };
        let on_card = app_lib::runtime::gpu_layers_in_use()
            .map_or("none".to_string(), |(on, total)| format!("{on} of {total} layers on the graphics card"));
        let (used, free) = memory_mb();
        let _ = writeln!(
            out,
            "== {name}\nLoaded in {:.0} s, {} ({on_card}); this test uses {used} MB, {free} MB of memory left",
            started.elapsed().as_secs_f64(),
            loaded.acceleration.label()
        );
        println!("loaded in {:.0} s, {on_card}", started.elapsed().as_secs_f64());
        let mut total_tokens = 0u32;
        let mut total_seconds = 0.0;
        for question in QUESTIONS {
            let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, engine, question, 4_096);
            let mut raw = String::new();
            let mut tokens = 0u32;
            let asked = Instant::now();
            let mut first: Option<f64> = None;
            let _ = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 400, 4_096, None, |piece| {
                if first.is_none() {
                    first = Some(asked.elapsed().as_secs_f64());
                }
                tokens += 1;
                raw.push_str(&piece);
                true
            });
            let seconds = asked.elapsed().as_secs_f64();
            let writing = (seconds - first.unwrap_or(0.0)).max(0.001);
            total_tokens += tokens;
            total_seconds += seconds;
            let answer = app_lib::commands::clean_reply_for_bench(&raw);
            let (used, _) = memory_mb();
            let line = format!(
                "\nQ: {question}\n  {seconds:.1} s total, first word after {:.1} s, {:.1} words/s writing, {tokens} tokens, {used} MB\n  A: {}\n",
                first.unwrap_or(0.0),
                tokens as f64 / writing,
                answer.replace('\n', " ")
            );
            println!("{line}");
            out.push_str(&line);
        }
        let _ = writeln!(out, "\n{name}: {total_tokens} tokens in {total_seconds:.0} s\n");
        drop(loaded);
        std::fs::write(&out_path, &out).ok();
    }
    std::fs::write(&out_path, &out).expect("write results");
    println!("\nDone. Results: {}", out_path.display());
}
