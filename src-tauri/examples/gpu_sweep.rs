//! What each way of splitting an engine between the processor and the graphics
//! card is worth on THIS machine. For every engine: processor only, GreenCube's
//! own fit, every layer on the card, and half of them — each in a fresh process
//! so the card starts empty — timing the app's real chat prompt (reading) and a
//! 128-token answer (writing). One results file to send back.
//!
//! Built for friends' machines (2026-10-01): a 4 GB GTX 1650 ran E4B at ~20
//! tok/s writing in the field, while the engine choice still treats a card under
//! 6 GB as no help for E4B, and Pawel's 8 GB card showed holding layers back can
//! cost 6x. Specs cannot settle it; this measures it.
//!
//! gpu_sweep [engine.gguf …]   (no engines: every engine in the models folder)
//! Needs a build with --features vulkan to use the card at all.

use std::io::Write;
use std::process::Command;
use std::time::Instant;

const QUESTION: &str = "Explain how a refrigerator keeps food cold, in a short paragraph.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--one") {
        one(&args[1]);
        return;
    }

    let engines: Vec<String> = if args.is_empty() {
        let dir = app_lib::models::models_dir();
        let mut found: Vec<String> = std::fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("gguf")))
                    .filter(|p| !p.to_string_lossy().to_lowercase().contains("mmproj"))
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        found
    } else {
        args
    };

    keep_awake();
    let hw = app_lib::hardware::detect();
    if hw.on_battery_power {
        println!("This laptop is on battery: Windows slows it down. Plug it in for fair numbers.\n");
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let out_path = format!("gpu-sweep-{stamp}.txt");
    let mut out = std::fs::File::create(&out_path).expect("results file");
    let mut say = |line: String| {
        println!("{line}");
        writeln!(out, "{line}").ok();
    };
    say(format!(
        "GreenCube gpu_sweep {} | {} threads, {} GB RAM ({} usable, {} free), card {} GB, laptop={}",
        env!("CARGO_PKG_VERSION"),
        hw.cpu_threads,
        hw.total_ram_gb,
        app_lib::hardware::usable_total_ram_gb(),
        hw.available_ram_gb,
        hw.gpu_vram_gb,
        hw.is_laptop_likely
    ));
    say(format!("question: {QUESTION}"));

    let me = std::env::current_exe().expect("own path");
    let started = Instant::now();
    for (n, engine) in engines.iter().enumerate() {
        say(format!("\n== {engine}"));
        println!("   (engine {} of {}, {:.0} min so far)", n + 1, engines.len(), started.elapsed().as_secs_f64() / 60.0);
        // The first load after a while reads the engine from disk, and a
        // person meets that too — but it lands on whichever split happens to
        // go first (the laptop's first processor run read at 40 tok/s, the
        // next at 155, 2026-10-01). So it is reported on its own, and the
        // splits are compared on the runs after it, each twice.
        let cold = run(&me, engine, None);
        say(format!("{:>14}   : {cold} | {}", "first start", power()));
        let total_layers = field(&cold, "layers_total").and_then(|v| v.parse::<u32>().ok());
        let mut splits = vec![
            ("processor".to_string(), Some("0".to_string())),
            ("greencube fit".to_string(), None),
            ("all on card".to_string(), Some("999".to_string())),
            // The engine on the card, the conversation memory in RAM: frees
            // card room, costs a trip to RAM for every word (Hector, 10-04).
            ("card, mem RAM".to_string(), Some("999+ram".to_string())),
        ];
        if let Some(total) = total_layers.filter(|t| *t > 1) {
            splits.push((format!("{} of {total}", total / 2), Some((total / 2).to_string())));
        }
        for round in 1..=2 {
            for (label, layers) in &splits {
                let line = run(&me, engine, layers.as_deref());
                say(format!("{label:>14} #{round}: {line} | {}", power()));
            }
        }
    }
    say(format!("\ntook {:.0} min", started.elapsed().as_secs_f64() / 60.0));
    println!("\nSaved {out_path}");
}

/// Plugged in or on battery, checked at each run: a laptop on battery is
/// slowed by Windows, and someone may plug in halfway.
fn power() -> &'static str {
    if app_lib::hardware::detect().on_battery_power {
        "ON BATTERY"
    } else {
        "plugged in"
    }
}

/// The test takes half an hour or more with nobody touching the PC, which is
/// exactly when Windows puts it to sleep and the test stops. Asks Windows to
/// stay awake (the screen may still turn off) until the program ends.
#[cfg(windows)]
fn keep_awake() {
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    // SAFETY: plain flags in, previous state out.
    unsafe {
        SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
    }
}

#[cfg(not(windows))]
fn keep_awake() {}

fn run(me: &std::path::Path, engine: &str, layers: Option<&str>) -> String {
    let mut cmd = Command::new(me);
    cmd.args(["--one", engine]);
    let kv_in_ram = layers.is_some_and(|n| n.ends_with("+ram"));
    match layers {
        Some(n) => cmd.env("GREENCUBE_GPU_LAYERS", n.trim_end_matches("+ram")),
        None => cmd.env_remove("GREENCUBE_GPU_LAYERS"),
    };
    if kv_in_ram {
        cmd.env("GREENCUBE_KV_IN_RAM", "1");
    } else {
        cmd.env_remove("GREENCUBE_KV_IN_RAM");
    }
    match cmd.output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout)
            .lines()
            .find(|l| l.starts_with("RESULT "))
            .map(|l| l.trim_start_matches("RESULT ").to_string())
            .unwrap_or_else(|| {
                let err = String::from_utf8_lossy(&output.stderr);
                let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no output");
                format!("FAILED ({})", last.chars().take(160).collect::<String>())
            }),
        Err(error) => format!("FAILED to start ({error})"),
    }
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split_whitespace().find_map(|part| part.strip_prefix(&format!("{name}=")))
}

/// One configuration, in its own process: load, read the real chat prompt,
/// write up to 128 tokens.
fn one(engine: &str) {
    let t0 = Instant::now();
    let loaded = match app_lib::runtime::load_model(engine) {
        Ok(loaded) => loaded,
        Err(error) => {
            println!("RESULT load failed: {error}");
            return;
        }
    };
    let load_s = t0.elapsed().as_secs_f64();
    let (on_card, total) = app_lib::runtime::gpu_layers_in_use().unwrap_or((0, loaded.model.n_layer()));
    let on_card = if loaded.acceleration.label().to_lowercase().contains("cpu") { 0 } else { on_card };

    let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, engine, QUESTION, 4_096);
    let t1 = Instant::now();
    let mut first = None;
    let mut tokens = 0usize;
    let result = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 128, 4_096, None, |_| {
        if first.is_none() {
            first = Some(t1.elapsed().as_secs_f64());
        }
        tokens += 1;
        true
    });
    if let Err(error) = result {
        println!("RESULT generation failed: {error}");
        return;
    }
    let total_s = t1.elapsed().as_secs_f64();
    let read_s = first.unwrap_or(total_s);
    let read_tokens = app_lib::inference::last_tokens_read();
    println!(
        "RESULT read={:.0}tok/s write={:.1}tok/s first_word={read_s:.1}s load={load_s:.1}s layers_on_card={on_card} layers_total={total} on={}",
        read_tokens as f64 / read_s.max(0.001),
        tokens.saturating_sub(1) as f64 / (total_s - read_s).max(0.001),
        loaded.acceleration.label(),
    );
}
