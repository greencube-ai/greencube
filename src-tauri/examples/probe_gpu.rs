//! Does GreenCube put an engine on the graphics chip, and how fast is it then?
//! Loads through the app's own loader (so its fitting decision is the one
//! logged), then times reading a ~700-token prompt and writing 128 tokens.
//!
//! cargo run --release --features vulkan --example probe_gpu -- <engine.gguf> [cpu]
//! Pass `cpu` to load the same engine with the graphics chip left out.

use std::time::Instant;

struct StderrLog(Instant);

impl log::Log for StderrLog {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) && record.target().starts_with("app") {
            eprintln!("{:>7.2}s {} {}", self.0.elapsed().as_secs_f64(), record.level(), record.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    let logger: &'static StderrLog = Box::leak(Box::new(StderrLog(Instant::now())));
    log::set_logger(logger).expect("logger");
    log::set_max_level(log::LevelFilter::Info);

    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: probe_gpu <engine.gguf> [cpu]");
    let cpu_only = args.next().as_deref() == Some("cpu");

    let t0 = Instant::now();
    let loaded = if cpu_only {
        app_lib::runtime::load_model_cpu_only(&path)
    } else {
        app_lib::runtime::load_model(&path)
    }
    .expect("load");
    println!("loaded in {:.1}s on {}", t0.elapsed().as_secs_f64(), loaded.acceleration.label());
    println!(
        "layers on card {:?}, window decided by the card: {:?}",
        app_lib::runtime::gpu_layers_in_use(),
        app_lib::runtime::window_on_card()
    );

    let paragraph = "The water cycle moves water between the oceans, the air and the land. \
        Heat from the sun evaporates water, the vapour rises and cools into clouds, and the \
        water falls again as rain or snow, running into rivers and back to the sea. ";
    let prompt = format!(
        "<start_of_turn>user\n{}\nSummarise this in two sentences.<end_of_turn>\n<start_of_turn>model\n",
        paragraph.repeat(14)
    );
    let t1 = Instant::now();
    let mut first: Option<f64> = None;
    let mut tokens = 0usize;
    let mut text = String::new();
    app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 128, 4_096, None, |piece| {
        text.push_str(&piece);
        if first.is_none() {
            first = Some(t1.elapsed().as_secs_f64());
        }
        tokens += 1;
        true
    })
    .expect("generate");
    let total = t1.elapsed().as_secs_f64();
    let read = first.unwrap_or(total);
    let prompt_tokens = app_lib::inference::last_tokens_read();
    println!("TEXT {}", text.replace('\n', " "));
    println!(
        "RESULT {}: read {prompt_tokens} tokens in {read:.1}s ({:.0} tok/s), wrote {tokens} in {:.1}s ({:.1} tok/s)",
        loaded.acceleration.label(),
        prompt_tokens as f64 / read.max(0.001),
        total - read,
        (tokens.saturating_sub(1)) as f64 / (total - read).max(0.001)
    );
}
