//! Test only: how long an answer stands still while the graphics driver makes new programs.
//! step_sizes <model.gguf> <0|1: make the step sizes ready first>
use app_lib::{commands, engine_backends, inference, runtime};
use std::time::{Duration, Instant};

struct Log;
impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Info }
    fn log(&self, r: &log::Record) { if self.enabled(r.metadata()) { eprintln!("[{}] {}", r.level(), r.args()); } }
    fn flush(&self) {}
}
static LOG: Log = Log;

const ASKS: [&str; 4] = [
    "What should I check before I buy a second-hand bicycle?",
    "Write this text again, word for word, but in the past tense: The baker opens the shop at six. He puts the bread in the window and turns on the lights. His sister brings the coffee machine and fills it with water. At seven the first people come in, buy a warm roll and talk about the weather.",
    "Write a Python function that counts how often each word appears in a text file. Only the code.",
    "Explica en pocas frases por que el cielo es azul de dia y rojo al atardecer.",
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (path, prepare) = (&args[1], args[2] == "1");
    let _ = log::set_logger(&LOG).map(|_| log::set_max_level(log::LevelFilter::Info));
    let clock = Instant::now();
    let loaded = runtime::load_model(path).expect("load");
    inference::load_mtp_companion(loaded.backend, &loaded.model, path, loaded.acceleration != runtime::AccelerationMode::Cpu);
    let window = commands::ctx_size_for(path);
    println!("engine {}, {}, window {window}, loaded in {:.1} s", engine_backends::gpu_engine().map_or("none", |e| e.label()), loaded.acceleration.label(), clock.elapsed().as_secs_f64());
    // As the app does at its start.
    let clock = Instant::now();
    commands::prime_chat_instructions(loaded.backend, &loaded.model, path, window);
    println!("instructions read in {:.1} s", clock.elapsed().as_secs_f64());
    if prepare {
        let clock = Instant::now();
        inference::prepare_step_sizes(loaded.backend, &loaded.model, Duration::from_secs(90));
        println!("steps made ready in {:.1} s", clock.elapsed().as_secs_f64());
    }
    for (n, ask) in ASKS.iter().enumerate() {
        let prompt = commands::chat_prompt_for_bench(&loaded.model, path, ask, window);
        let (start, mut last, mut first, mut words, mut gaps, mut answer) = (Instant::now(), 0.0f64, None, 0usize, Vec::new(), String::new());
        let end = inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 200, window, None, |piece| {
            let now = start.elapsed().as_secs_f64();
            if first.is_none() { first = Some(now) } else { gaps.push(now - last) }
            last = now;
            words += 1;
            answer.push_str(&piece);
            true
        });
        gaps.sort_by(|a, b| b.total_cmp(a));
        let still: f64 = gaps.iter().filter(|gap| **gap > 0.5).sum();
        println!("answer {}: {words} words in {last:.1} s, first after {:.1} s, stood still {still:.1} s, longest pauses {:.1?}{}", n + 1, first.unwrap_or(0.0), &gaps[..gaps.len().min(5)], end.err().map(|e| format!(", ERROR {e}")).unwrap_or_default());
        println!("   {}", answer.trim().replace('\n', "\n   "));
    }
}
