use crate::llm_text::ModelText;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::hardware;
use crate::models;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct BenchmarkResult {
    pub timestamp: u64,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub total_ram_gb: u64,
    pub available_ram_gb: u64,
    pub gpu_vram_gb: u64,
    pub cpu_threads: u64,
    pub has_battery: bool,
    pub is_laptop_likely: bool,
    pub selected_model_id: String,
    pub selected_model_name: String,
    pub acceleration_mode: String,
    pub model_load_ms: Option<u64>,
    pub tokenize_ms: Option<u64>,
    pub prefill_tokens: Option<usize>,
    pub prefill_ms: Option<u64>,
    pub prefill_tok_per_sec: Option<f64>,
    pub decode_tokens: Option<usize>,
    pub decode_ms: Option<u64>,
    pub decode_tok_per_sec: Option<f64>,
    /// Writing speed with the graphics card left out, measured straight after
    /// the main pass on the same machine. Only present when the main pass used
    /// a card — there is nothing to compare against otherwise.
    pub cpu_only_decode_tok_per_sec: Option<f64>,
    /// Which way round won, in plain words, for the "what your computer can do"
    /// screen: "graphics card" or "processor".
    pub faster_on: Option<String>,
    /// How long a typical message takes with the card helping, and on the
    /// processor alone. They decide `faster_on`; see `compare_with_processor`.
    #[serde(default)]
    pub card_message_secs: Option<f64>,
    #[serde(default)]
    pub processor_message_secs: Option<f64>,
    pub context_size: u32,
    pub error: Option<String>,
}

fn benchmark_dir() -> PathBuf {
    if cfg!(target_os = "windows") {
        models::models_dir()
            .parent()
            .unwrap_or(&PathBuf::from("C:\\"))
            .join("greencube_benchmarks")
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".greencube").join("benchmarks")
    }
}

fn benchmark_file() -> PathBuf {
    benchmark_dir().join("benchmark_results.jsonl")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn os_string() -> String {
    if cfg!(target_os = "windows") {
        "windows".to_string()
    } else if cfg!(target_os = "macos") {
        "macos".to_string()
    } else if cfg!(target_os = "linux") {
        "linux".to_string()
    } else {
        "unknown".to_string()
    }
}

fn arch_string() -> String {
    if cfg!(target_arch = "x86_64") {
        "x86_64".to_string()
    } else if cfg!(target_arch = "aarch64") {
        "aarch64".to_string()
    } else {
        std::env::consts::ARCH.to_string()
    }
}

/// Save a benchmark result as a JSONL line.
fn save_result(result: &BenchmarkResult) {
    let dir = benchmark_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!("Failed to create benchmark dir: {e}");
        return;
    }

    let line = match serde_json::to_string(result) {
        Ok(json) => json,
        Err(e) => {
            log::warn!("Failed to serialize benchmark: {e}");
            return;
        }
    };

    use std::io::Write;
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(benchmark_file())
    {
        Ok(mut f) => {
            if let Err(e) = writeln!(f, "{}", line) {
                log::warn!("Failed to write benchmark: {e}");
            }
        }
        Err(e) => log::warn!("Failed to open benchmark file: {e}"),
    }
}

/// Run a quick inference benchmark on the given model, loading it for the
/// purpose. Only right when no OTHER copy of an engine sits on the graphics
/// card: the copy loaded here would find the card full, land on the
/// processor, and the app would file the processor's speed as the machine's
/// (a friend's GTX 1650, 2026-09-23 log: 3-5 tok/s recorded, ~20 in real
/// chats). With an engine already resident, use `benchmark_engine`.
pub fn run_benchmark(model_path: &str) -> BenchmarkResult {
    let mut result = new_result(model_path);
    let load_start = Instant::now();
    let loaded = match crate::runtime::load_model(model_path) {
        Ok(l) => l,
        Err(e) => {
            result.error = Some(format!("Model load failed: {e}"));
            save_result(&result);
            return result;
        }
    };
    result.model_load_ms = Some(load_start.elapsed().as_millis() as u64);
    result.acceleration_mode = loaded.acceleration.label().to_string();
    let on_gpu = loaded.acceleration != crate::runtime::AccelerationMode::Cpu;
    let Some(sample) = measure(&mut result, loaded.backend, &loaded.model) else {
        return result;
    };
    drop(loaded);
    compare_with_processor(&mut result, model_path, on_gpu);
    finish(result, &sample)
}

/// What a startup measurement that did not run records. Never saved, like
/// CANCELLED: nothing was measured, so there is nothing to remember.
pub const NOT_RESIDENT: &str = "skipped: that engine is not the one in memory";

/// Time an engine that is already in memory — the copy that answers — rather
/// than loading a second one beside it.
///
/// `wait` is the difference between the two callers. The startup pass never
/// waits for the engine and never replaces it: if the engine is busy or is not
/// this one, it records CANCELLED or NOT_RESIDENT and tries again later. The
/// tune-up is something the person asked for and is watching, so it waits its
/// turn, and to time an engine that is not the resident one it lets the
/// resident one go first — two engines in memory at once is how the second
/// ends up on the processor and the number ends up wrong.
pub(crate) fn benchmark_engine(
    loaded: &std::sync::Mutex<Option<crate::commands::LoadedState>>,
    model_path: &str,
    wait: bool,
) -> BenchmarkResult {
    let mut result = new_result(model_path);
    let mut guard = if wait {
        match loaded.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    } else {
        match loaded.try_lock() {
            Ok(guard) => guard,
            Err(_) => {
                result.error = Some(CANCELLED.to_string());
                return result;
            }
        }
    };
    let resident = guard.as_ref().is_some_and(|ls| ls.path() == model_path);
    if !resident {
        if !wait {
            result.error = Some(NOT_RESIDENT.to_string());
            return result;
        }
        *guard = None;
        drop(guard);
        return run_benchmark(model_path);
    }
    let Some(ls) = guard.as_ref() else {
        result.error = Some(NOT_RESIDENT.to_string());
        return result;
    };
    result.model_load_ms = None;
    result.acceleration_mode = ls.acceleration().label().to_string();
    let on_gpu = ls.on_gpu();
    let Some(sample) = measure(&mut result, ls.backend(), ls.model()) else {
        return result;
    };
    drop(guard);
    compare_with_processor(&mut result, model_path, on_gpu);
    finish(result, &sample)
}

fn new_result(model_path: &str) -> BenchmarkResult {
    let hw = hardware::detect();
    let ctx_size = models::context_size_for_path(model_path);

    // Name the model that was actually timed. Startup now benchmarks the
    // engine the user chose, and this used to record the automatic pick
    // whatever file it was given, which would file Llama's numbers under
    // Gemma's name.
    let benched = Path::new(model_path)
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(models::lookup_by_filename);
    let file_label = Path::new(model_path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(model_path)
        .to_string();
    let benched_id = benched.map_or_else(|| file_label.clone(), |m| m.id.to_string());
    let benched_name = benched.map_or(file_label, |m| m.display_name.to_string());

    let result = BenchmarkResult {
        timestamp: now_unix(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: os_string(),
        arch: arch_string(),
        total_ram_gb: hw.total_ram_gb,
        available_ram_gb: hw.available_ram_gb,
        gpu_vram_gb: hw.gpu_vram_gb,
        cpu_threads: hw.cpu_threads,
        has_battery: hw.has_battery,
        is_laptop_likely: hw.is_laptop_likely,
        selected_model_id: benched_id,
        selected_model_name: benched_name,
        acceleration_mode: String::new(),
        model_load_ms: None,
        tokenize_ms: None,
        prefill_tokens: None,
        prefill_ms: None,
        prefill_tok_per_sec: None,
        decode_tokens: None,
        decode_ms: None,
        decode_tok_per_sec: None,
        cpu_only_decode_tok_per_sec: None,
        faster_on: None,
        card_message_secs: None,
        processor_message_secs: None,
        context_size: ctx_size,
        error: None,
    };

    result
}

const BENCH_PASSAGE: &str = "A library keeps books on shelves sorted by subject, and each shelf holds \
    many books. Readers borrow books, return them, and ask the staff for help when a \
    title is missing. ";
const BENCH_QUESTION: &str = "Explain the concept of recursion in three sentences.";

/// What the timed run left behind for the log line.
struct Sample {
    decoded: usize,
    decode_elapsed: std::time::Duration,
}

/// Read a fixed prompt and write up to 96 tokens, filling in the speeds.
/// `None` when it could not finish: an error is recorded and saved, a
/// cancellation is recorded and not saved.
fn measure(
    result: &mut BenchmarkResult,
    backend: &llama_cpp_2::llama_backend::LlamaBackend,
    model: &llama_cpp_2::model::LlamaModel,
) -> Option<Sample> {
    let ctx_size = result.context_size;
    // Fixed benchmark prompt, deterministic, and long enough to time reading.
    // It was the question alone, ~10 tokens: the first pass's fixed start-up
    // cost swamped it, and friends' logs (2026-10-01) filed "reads 2 tok/s"
    // for a graphics card that reads ~2,000, and E2B measured 14-16 tok/s on
    // the laptop where it reads a real 1,300-token chat prompt at 35. That
    // number sets how much conversation the app believes it can afford to read.
    let prompt = format!("{}\n{BENCH_QUESTION}", BENCH_PASSAGE.repeat(16));
    let prompt = prompt.as_str();

    use crate::llm_text::AddBos;
    let tok_start = Instant::now();
    let tokens = match model.str_to_token(prompt, AddBos::Always) {
        Ok(t) => t,
        Err(e) => {
            result.error = Some(format!("Tokenization failed: {e}"));
            save_result(result);
            return None;
        }
    };
    result.tokenize_ms = Some(tok_start.elapsed().as_millis() as u64);
    result.prefill_tokens = Some(tokens.len());

    // The context chat itself makes: the same threads, cache type and batch.
    // llama.cpp's defaults timed a different engine setup — on the laptop E2B
    // wrote at ~6 tok/s here and ~14 in chat (2026-10-04) — and the processor
    // side of the card-or-processor comparison was handicapped the same way.
    let bench_ctx_size = ctx_size.min(4096);
    let mut ctx = match crate::inference::new_side_context(backend, model, bench_ctx_size) {
        Ok((c, _)) => c,
        Err(e) => {
            result.error = Some(format!("Context creation failed: {e}"));
            save_result(result);
            return None;
        }
    };

    // Prefill benchmark
    use llama_cpp_2::llama_batch::LlamaBatch;
    // One untimed token first: the first pass on a graphics card builds its
    // pipelines, a one-off a person never meets again after the first answer.
    {
        let mut warm = LlamaBatch::new(1, 1);
        if warm.add(tokens[0], 0, &[0], true).is_ok() {
            let _ = ctx.decode(&mut warm);
        }
        ctx.clear_kv_cache();
    }
    let prefill_start = Instant::now();
    {
        let mut batch = LlamaBatch::new(tokens.len(), 1);
        for (i, &token) in tokens.iter().enumerate() {
            let is_last = i == tokens.len() - 1;
            if batch.add(token, i as i32, &[0], is_last).is_err() {
                result.error = Some("Batch add failed during prefill".to_string());
                save_result(result);
                return None;
            }
        }
        if ctx.decode(&mut batch).is_err() {
            result.error = Some("Prefill decode failed".to_string());
            save_result(result);
            return None;
        }
    }
    let prefill_elapsed = prefill_start.elapsed();
    result.prefill_ms = Some(prefill_elapsed.as_millis() as u64);
    if prefill_elapsed.as_secs_f64() > 0.0 {
        result.prefill_tok_per_sec = Some(tokens.len() as f64 / prefill_elapsed.as_secs_f64());
    }

    // Decode benchmark. 96 tokens, not the 32 this used to write: the number it
    // produces is what the app quotes as "this page will take about N minutes",
    // and 32 tokens is a small enough sample that one scheduling hiccup moved
    // the estimate by minutes. Three times the sample costs about eleven extra
    // seconds on a 6 tok/s laptop, once a day, in the background.
    //
    // The prompt asks for three sentences, so the model has plenty left to say
    // at 96 and the loop below rarely stops early on an end-of-text token.
    let max_decode = 96usize;
    let decode_start = Instant::now();
    let mut decoded = 0usize;
    let mut sampler = llama_cpp_2::sampling::LlamaSampler::greedy();
    let mut n_cur = tokens.len() as i32;
    let mut batch = LlamaBatch::new(1, 1);

    for _ in 0..max_decode {
        // Someone started asking something. Stop immediately and save nothing:
        // their answer matters more than our measurement, and a number timed
        // while competing for the same processor would be wrong anyway — it
        // would tell the app this machine is slower than it is, and every "this
        // page will take about N minutes" estimate would inherit the lie.
        if !engine_is_idle(0) {
            log::info!("Benchmark cancelled: the engine is answering somebody");
            result.error = Some(CANCELLED.to_string());
            return None;
        }

        let next_token = sampler.sample(&ctx, -1);

        if model.is_eog_token(next_token) {
            break;
        }
        decoded += 1;

        batch.clear();
        if batch.add(next_token, n_cur, &[0], true).is_err() {
            break;
        }
        n_cur += 1;
        if ctx.decode(&mut batch).is_err() {
            break;
        }
    }

    let decode_elapsed = decode_start.elapsed();
    result.decode_tokens = Some(decoded);
    result.decode_ms = Some(decode_elapsed.as_millis() as u64);
    if decode_elapsed.as_secs_f64() > 0.0 && decoded > 0 {
        result.decode_tok_per_sec = Some(decoded as f64 / decode_elapsed.as_secs_f64());
    }
    Some(Sample {
        decoded,
        decode_elapsed,
    })
}

// ── Card or processor ──────────────────────────────────────────────────────
//
// Whether offloading to the graphics chip helps cannot be read off the
// specification: on an Intel Core Ultra 5 125U (2026-09-20) the small engine
// wrote faster on the processor and the larger one gained from the chip. So
// measure, once a day, and let the machine in front of us decide. Two ways
// that went wrong (2026-10-19):
//
// - One number, no margin. Only writing was compared, and whichever side was
//   a hair quicker won. On the laptop the processor measured 13.5-16.4 tok/s
//   against the card's 13.9-15.2, so the verdict flipped from run to run; in
//   the app itself, the same six messages on each side, the card read at 199
//   against 166 and wrote at 15.2 against 13.6: 18.4 s a message against
//   21.6. The processor's number here runs a little high, and reading, where
//   the card is strongest, was left out.
// - One moment decided the day. Giovanni's RTX 4060 measured 61-64 tok/s on
//   three days; on the fourth something else held the card (1.8 GB of RAM
//   free, the instructions took 21.6 s to read instead of 0.6), it measured
//   11.3 against the processor's 13.9, and E4B went to the processor for the
//   day at about a quarter of its speed.
//
// So both sides are timed the same way, reading and writing, compared over a
// typical message; the processor has to win clearly; and a card measured far
// below its own usual speed was busy, so that run decides nothing. (Timing
// both at chat's depth instead was tried and dropped: on the laptop it had
// the card writing at 10 tok/s where the app writes at 15.)

/// A typical cached-chat turn (Turn 2+ with prefix caching): most of the
/// conversation prefix is already cached, so a follow-up reads ~180 new tokens
/// and writes ~250 tokens, which is where the wait is felt.
const TYPICAL_READ: f64 = 180.0;
const TYPICAL_WRITE: f64 = 250.0;
/// How much quicker the processor has to be before the card is left out: the
/// card is the default, and the processor's measured speed ran ~10% above
/// what it does in chat on the laptop.
const PROCESSOR_MARGIN: f64 = 1.15;
/// Below this share of its own best for this engine, the card was busy.
const BUSY_CARD_SHARE: f64 = 0.5;

/// A typical message's time from measured reading and writing speeds.
fn typical_message_secs(read_tok_per_sec: f64, write_tok_per_sec: f64) -> Option<f64> {
    (read_tok_per_sec > 0.0 && write_tok_per_sec > 0.0)
        .then(|| TYPICAL_READ / read_tok_per_sec + TYPICAL_WRITE / write_tok_per_sec)
}

/// The processor is chosen only when it is clearly quicker.
fn processor_is_clearly_faster(card_secs: f64, processor_secs: f64) -> bool {
    processor_secs * PROCESSOR_MARGIN < card_secs
}

/// The card's own best writing speed for this engine, from earlier runs on
/// this machine.
fn usual_card_speed(results: &[BenchmarkResult], model_id: &str) -> Option<f64> {
    results
        .iter()
        .rev()
        .filter(|r| r.selected_model_id == model_id && r.error.is_none() && r.acceleration_mode != "CPU")
        .filter_map(|r| r.decode_tok_per_sec)
        .filter(|rate| rate.is_finite() && *rate > 0.0)
        .take(10)
        .reduce(f64::max)
}

/// Something else had the card while it was timed.
fn card_was_busy(results: &[BenchmarkResult], model_id: &str, card_now: f64) -> Option<f64> {
    usual_card_speed(results, model_id).filter(|usual| card_now < usual * BUSY_CARD_SHARE)
}

/// The same measurement as the main pass, on a copy of the engine loaded on
/// the processor alone. (reading, writing) in tok/s.
fn room_for_a_second_copy(model_path: &str) -> bool {
    let file_bytes = std::fs::metadata(model_path).map(|m| m.len()).unwrap_or(0);
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let free = crate::hardware::available_memory_bytes(&sys);
    const GB: u64 = 1024 * 1024 * 1024;
    free >= file_bytes + 3 * GB
}

fn processor_rates(model_path: &str) -> Option<(f64, f64)> {
    let _cpu_only = crate::inference::ForceProcessorOnly::set();
    let loaded = crate::runtime::load_model_cpu_only(model_path).ok()?;
    // Someone asked something while it loaded: their answer first, the copy goes.
    if !engine_is_idle(0) {
        log::info!("Acceleration A/B: a message came while the copy loaded; dropped it");
        return None;
    }
    let mut side = new_result(model_path);
    measure(&mut side, loaded.backend, &loaded.model)?;
    Some((side.prefill_tok_per_sec?, side.decode_tok_per_sec?))
}

/// Bench hook (examples/card_or_processor): one side's (reading, writing).
#[doc(hidden)]
pub fn rates_for_bench(model_path: &str, processor_only: bool) -> Option<(f64, f64)> {
    if processor_only {
        return processor_rates(model_path);
    }
    let loaded = crate::runtime::load_model(model_path).ok()?;
    let mut side = new_result(model_path);
    measure(&mut side, loaded.backend, &loaded.model)?;
    Some((side.prefill_tok_per_sec?, side.decode_tok_per_sec?))
}

/// Bench hook: the decision rule, for the example's verdicts.
#[doc(hidden)]
pub fn verdict_for_bench(card: (f64, f64), processor: (f64, f64)) -> Option<&'static str> {
    let card_secs = typical_message_secs(card.0, card.1)?;
    let processor_secs = typical_message_secs(processor.0, processor.1)?;
    Some(if processor_is_clearly_faster(card_secs, processor_secs) { "processor" } else { "graphics card" })
}

fn compare_with_processor(result: &mut BenchmarkResult, model_path: &str, on_gpu: bool) {
    let (Some(card_read), Some(card_write)) = (result.prefill_tok_per_sec, result.decode_tok_per_sec) else {
        return;
    };
    if !on_gpu {
        return;
    }
    if let Some(usual) = card_was_busy(&load_results(), &result.selected_model_id, card_write) {
        log::info!(
            "Acceleration A/B skipped: the card wrote {card_write:.1} tok/s, under half its usual {usual:.1} here, so something else had it; keeping the last choice"
        );
        return;
    }
    // Only if they are still away. This loads the engine a second time, and
    // if somebody has started asking something, their answer matters more than
    // knowing which way round is quicker. It keeps until tomorrow.
    if !engine_is_idle(5) {
        return;
    }
    // Only with room for a second copy AND the answering engine's next message. With 2 GB free the copy loaded
    // anyway, the app closed without a word a minute later, and the next chat's window was cut to 4,096 tokens,
    // dropping 10 of 12 messages of a study session (Hector's laptop, 0.1.52, 4-5 Dec).
    if !room_for_a_second_copy(model_path) {
        log::info!("Acceleration A/B skipped: not enough free memory for a second copy beside the chat; keeping the last choice");
        return;
    }
    let Some((cpu_read, cpu_write)) = processor_rates(model_path) else {
        log::info!("Acceleration A/B skipped: the processor-only pass did not finish");
        return;
    };
    let (Some(card_secs), Some(cpu_secs)) =
        (typical_message_secs(card_read, card_write), typical_message_secs(cpu_read, cpu_write))
    else {
        return;
    };
    result.cpu_only_decode_tok_per_sec = Some(cpu_write);
    result.card_message_secs = Some(card_secs);
    result.processor_message_secs = Some(cpu_secs);
    let winner = if processor_is_clearly_faster(card_secs, cpu_secs) { "processor" } else { "graphics card" };
    result.faster_on = Some(winner.to_string());
    log::info!(
        "Acceleration A/B: card reads {card_read:.0} and writes {card_write:.1} tok/s ({card_secs:.1} s a typical message), processor {cpu_read:.0} and {cpu_write:.1} ({cpu_secs:.1} s) — using the {winner}"
    );
}

fn finish(result: BenchmarkResult, sample: &Sample) -> BenchmarkResult {
    save_result(&result);
    log::info!(
        "Benchmark complete ({}): prefill {:.0} tok/s, decode {:.1} tok/s ({} tokens in {}ms)",
        if result.acceleration_mode.is_empty() { "unknown" } else { &result.acceleration_mode },
        result.prefill_tok_per_sec.unwrap_or(0.0),
        result.decode_tok_per_sec.unwrap_or(0.0),
        sample.decoded,
        sample.decode_elapsed.as_millis()
    );
    result
}

/// Load all saved benchmark results.
pub fn load_results() -> Vec<BenchmarkResult> {
    let path = benchmark_file();
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Get the most recent benchmark result, if any.
pub fn latest_result() -> Option<BenchmarkResult> {
    load_results().into_iter().last()
}

/// The most recent run that actually measured what `pick` asks for.
///
/// A benchmark that fails is still saved — with an error and no numbers — so it
/// becomes the latest result and any lookup through `latest_result` comes back
/// empty. One model load failing on a busy machine would then throw away a real
/// measurement and send the app back to a hardcoded guess, which is how a
/// correct wait estimate turns into a wrong one. The last speed this machine
/// actually managed is the better answer, so look back for it.
pub fn latest_measured<T>(pick: impl Fn(&BenchmarkResult) -> Option<T>) -> Option<T> {
    most_recent_measurement(&load_results(), pick)
}

/// The scan itself, over results oldest-first, so it can be tested without disk.
fn most_recent_measurement<T>(
    results: &[BenchmarkResult],
    pick: impl Fn(&BenchmarkResult) -> Option<T>,
) -> Option<T> {
    results.iter().rev().find_map(pick)
}

/// Hardware fingerprint that a saved GPU-vs-CPU verdict belongs to. Any change
/// in RAM, VRAM, or CPU threads invalidates the cached verdict immediately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HardwareStamp {
    total_ram_gb: u64,
    gpu_vram_gb: u64,
    cpu_threads: u64,
}

impl HardwareStamp {
    fn current() -> Self {
        let hw = hardware::detect();
        Self {
            total_ram_gb: hw.total_ram_gb,
            gpu_vram_gb: hw.gpu_vram_gb,
            cpu_threads: hw.cpu_threads,
        }
    }

    fn matches(self, r: &BenchmarkResult) -> bool {
        r.total_ram_gb == self.total_ram_gb
            && r.gpu_vram_gb == self.gpu_vram_gb
            && r.cpu_threads == self.cpu_threads
    }
}

/// Check if a benchmark should run (none in last 24 hours).
/// Did the graphics card actually win for this engine, last time we measured?
///
/// `None` means we have never compared the two on this machine, and the
/// existing specification-based rules decide.
pub fn gpu_is_worth_it(model_path: &str) -> Option<bool> {
    let filename = Path::new(model_path).file_name()?.to_str()?;
    let benched = models::lookup_by_filename(filename)?;
    last_verdict(&load_results(), benched.id, HardwareStamp::current(), now_unix())
}

/// How long a verdict stands for the same (model, app version, hardware).
/// Re-verifies automatically on any app update or hardware change, and after
/// 30 days so driver updates are picked up without flipping every few days.
const VERDICT_KEEPS_SECS: u64 = 30 * 86_400;

/// The most recent run that compared the two for this engine, by this version,
/// on this exact hardware, within the retention window. A run that decided
/// nothing (busy card, cancelled, failed, another engine) leaves that verdict
/// standing.
fn last_verdict(
    results: &[BenchmarkResult],
    model_id: &str,
    hw: HardwareStamp,
    now: u64,
) -> Option<bool> {
    most_recent_measurement(results, |r| {
        if r.selected_model_id != model_id
            || r.error.is_some()
            || r.app_version != env!("CARGO_PKG_VERSION")
            || !hw.matches(r)
            || now.saturating_sub(r.timestamp) > VERDICT_KEEPS_SECS
        {
            return None;
        }
        match r.faster_on.as_deref() {
            Some("processor") => Some(false),
            Some("graphics card") => Some(true),
            _ => None,
        }
    })
}

// ── Never measure while somebody is waiting on an answer ───────────────────
//
// The measurement decodes 96 tokens, and since the acceleration A/B it loads
// the engine a second time and decodes 96 more. That is real work on the same
// processor, and it used to start on a five-second timer after launch — which
// is roughly when a person who just opened the app types their first question.
// The one thing the first answer must not be is slower because we were busy
// timing how fast answers are.
static ENGINE_IN_USE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static LAST_ENGINE_USE_UNIX: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What a cancelled run records instead of a time. Never saved — a cancelled
/// measurement is not a failed one, it simply did not happen, and the app
/// should try again rather than remember a wrong number.
pub const CANCELLED: &str = "cancelled: the engine was needed for an answer";

/// Held for the length of one generation.
pub struct EngineBusy;

impl EngineBusy {
    pub fn start() -> Self {
        ENGINE_IN_USE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        LAST_ENGINE_USE_UNIX.store(now_unix(), std::sync::atomic::Ordering::SeqCst);
        Self
    }
}

impl Drop for EngineBusy {
    fn drop(&mut self) {
        ENGINE_IN_USE.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        LAST_ENGINE_USE_UNIX.store(now_unix(), std::sync::atomic::Ordering::SeqCst);
    }
}

/// Quiet enough to measure: nothing generating now, and nothing recently
/// enough that another message is probably coming.
pub fn engine_is_idle(quiet_for_secs: u64) -> bool {
    if ENGINE_IN_USE.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        return false;
    }
    let last = LAST_ENGINE_USE_UNIX.load(std::sync::atomic::Ordering::SeqCst);
    // Nothing has run yet this launch — the app is sitting idle, which is the
    // best moment there is.
    last == 0 || now_unix().saturating_sub(last) >= quiet_for_secs
}

pub fn should_benchmark() -> bool {
    !engine_held_back_for_testing() && is_due(latest_result().as_ref(), now_unix())
}

/// GREENCUBE_NO_PRELOAD=1 (development only): open the app without loading an
/// engine or running the speed test, so the screens can be looked at while a
/// benchmark has the machine. The first message still loads an engine.
pub fn engine_held_back_for_testing() -> bool {
    cfg!(debug_assertions) && std::env::var("GREENCUBE_NO_PRELOAD").is_ok_and(|value| value == "1")
}

/// None in the last 24 hours, or the last one was made by another version of
/// the app: a new version can change the speed (0.1.42 put engines on the
/// graphics card), and the old number would stand for a day. A friend's log
/// (2026-10-01) showed 0.1.42 skipping its check because a pre-August build
/// had measured on the processor that morning.
fn is_due(last: Option<&BenchmarkResult>, now: u64) -> bool {
    match last {
        None => true,
        Some(last) => last.app_version != env!("CARGO_PKG_VERSION") || now.saturating_sub(last.timestamp) > 86_400,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measurement_by_another_version_is_due_again() {
        let now = 2_000_000_000;
        let this = BenchmarkResult { timestamp: now - 3_600, app_version: env!("CARGO_PKG_VERSION").into(), ..Default::default() };
        assert!(!is_due(Some(&this), now));
        let older = BenchmarkResult { app_version: "0.1.0".into(), ..this.clone() };
        assert!(is_due(Some(&older), now));
        assert!(is_due(Some(&BenchmarkResult { timestamp: now - 90_000, ..this }), now));
        assert!(is_due(None, now));
    }

    /// The startup measurement times the engine in memory or nothing: it never
    /// loads a second copy (that copy is what landed on the processor), and it
    /// never waits for an engine that is busy.
    #[test]
    fn the_startup_measurement_never_loads_a_second_copy_or_waits() {
        let path = "C:/models/not-a-real-engine.gguf";
        let nothing_loaded = std::sync::Mutex::new(None);
        let result = benchmark_engine(&nothing_loaded, path, false);
        assert_eq!(result.error.as_deref(), Some(NOT_RESIDENT));
        assert!(result.model_load_ms.is_none(), "nothing was loaded");

        let busy = std::sync::Mutex::new(None);
        let _held = busy.lock().unwrap();
        let result = benchmark_engine(&busy, path, false);
        assert_eq!(result.error.as_deref(), Some(CANCELLED), "busy means try later, not wait");
    }

    /// The measurement must never run while the engine is answering somebody.
    #[test]
    fn a_generation_in_flight_blocks_the_measurement() {
        // Nothing has generated yet this launch: the quietest it ever gets.
        assert!(engine_is_idle(20), "an untouched app is idle");

        let answering = EngineBusy::start();
        assert!(
            !engine_is_idle(0),
            "a generation in flight means the app is in use"
        );
        drop(answering);

        // It just finished, so it is not quiet yet — another message may well
        // be coming, and that is exactly when not to start competing.
        assert!(!engine_is_idle(20), "a reply that just ended is not quiet");
        assert!(engine_is_idle(0), "with no quiet period required, it is free");
    }

    fn speed(prefill: Option<f64>, error: Option<&str>) -> BenchmarkResult {
        BenchmarkResult {
            prefill_tok_per_sec: prefill,
            error: error.map(|e| e.to_string()),
            ..Default::default()
        }
    }

    fn measured(results: &[BenchmarkResult]) -> Option<f64> {
        most_recent_measurement(results, |r| {
            r.prefill_tok_per_sec
                .filter(|rate| rate.is_finite() && *rate > 0.0)
        })
    }

    /// The bug: one failed run and the app forgets how fast the machine is.
    #[test]
    fn a_failed_benchmark_does_not_erase_a_real_measurement() {
        let history = [
            speed(Some(180.0), None),
            speed(None, Some("Model load failed: out of memory")),
        ];
        assert_eq!(
            measured(&history),
            Some(180.0),
            "the last run failed, but the machine is still as fast as it measured"
        );
    }

    /// A newer real measurement always wins, including a slower one — the
    /// machine may genuinely have less to give than it did last week.
    #[test]
    fn the_newest_real_measurement_wins() {
        let history = [
            speed(Some(180.0), None),
            speed(None, Some("Prefill decode failed")),
            speed(Some(42.0), None),
        ];
        assert_eq!(measured(&history), Some(42.0));
    }

    /// Nothing measured yet, and nothing invented: the caller falls back to its
    /// assumption instead of dividing by a zero somebody wrote to disk.
    #[test]
    fn nothing_measured_stays_nothing() {
        assert_eq!(measured(&[]), None);
        assert_eq!(measured(&[speed(None, Some("Tokenization failed"))]), None);
        assert_eq!(measured(&[speed(Some(0.0), None)]), None);
        assert_eq!(measured(&[speed(Some(f64::NAN), None)]), None);
    }

    const NOW: u64 = 2_000_000_000;

    const TEST_HW: HardwareStamp = HardwareStamp {
        total_ram_gb: 16,
        gpu_vram_gb: 0,
        cpu_threads: 14,
    };

    fn run(model: &str, mode: &str, write: f64, faster_on: Option<&str>) -> BenchmarkResult {
        BenchmarkResult {
            timestamp: NOW - 3_600,
            app_version: env!("CARGO_PKG_VERSION").into(),
            total_ram_gb: TEST_HW.total_ram_gb,
            gpu_vram_gb: TEST_HW.gpu_vram_gb,
            cpu_threads: TEST_HW.cpu_threads,
            selected_model_id: model.into(),
            acceleration_mode: mode.into(),
            decode_tok_per_sec: Some(write),
            faster_on: faster_on.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn cached_chat_scoring_picks_fast_cpu_over_slow_igpu_and_keeps_fast_gpu() {
        // Modern AVX-VNNI laptop CPU (68 read, 13.2 write) vs slower iGPU (150 read, 8.1 write): CPU wins.
        assert_eq!(verdict_for_bench((150.0, 8.1), (68.0, 13.2)), Some("processor"));
        // Discrete GPU (500 read, 55 write) vs CPU (68 read, 13.2 write): GPU wins decisively.
        assert_eq!(verdict_for_bench((500.0, 55.0), (68.0, 13.2)), Some("graphics card"));
        // Older slow CPU (15 read, 6.0 write) vs iGPU (120 read, 5.5 write): iGPU still wins on prefill.
        assert_eq!(verdict_for_bench((120.0, 5.5), (15.0, 6.0)), Some("graphics card"));
    }

    /// The laptop, E2B (2026-10-19). In the app the card is quicker: reads 199
    /// and writes 15.2 tok/s, the processor 166 and 13.6. The daily test's
    /// worst round for the card (reads ~300, writes 13.9, against the
    /// processor's ~219 and 16.1) used to hand the day to the processor.
    #[test]
    fn the_processor_has_to_be_clearly_quicker_to_leave_the_card() {
        let in_the_app = (typical_message_secs(199.0, 15.2).unwrap(), typical_message_secs(166.0, 13.6).unwrap());
        assert!(!processor_is_clearly_faster(in_the_app.0, in_the_app.1));
        let worst_test = (typical_message_secs(300.0, 13.9).unwrap(), typical_message_secs(219.0, 16.1).unwrap());
        assert!(!processor_is_clearly_faster(worst_test.0, worst_test.1));
        assert!(!processor_is_clearly_faster(10.0, 9.0), "10% is within the test's own spread");
        assert!(processor_is_clearly_faster(10.0, 8.0));
        assert_eq!(typical_message_secs(0.0, 10.0), None);
    }

    /// Giovanni's RTX 4060 (2026-10-13/14/19): 64.3, 63.1 and 61.5 tok/s, then
    /// 11.3 while something else held the card. That run must decide nothing.
    #[test]
    fn a_card_far_below_its_own_usual_speed_was_busy() {
        let history = [
            run("gemma4-e4b", "Vulkan", 64.3, Some("graphics card")),
            run("gemma4-e4b", "Vulkan", 63.1, Some("graphics card")),
            run("gemma4-e4b", "CPU", 140.0, None),
            run("gemma4-e2b", "Vulkan", 200.0, Some("graphics card")),
            run("gemma4-e4b", "Vulkan", 61.5, Some("graphics card")),
        ];
        assert_eq!(card_was_busy(&history, "gemma4-e4b", 11.3), Some(64.3));
        assert_eq!(card_was_busy(&history, "gemma4-e4b", 40.0), None, "a slower day is not a busy card");
        assert_eq!(card_was_busy(&[], "gemma4-e4b", 11.3), None, "nothing to compare with on a first run");
    }

    /// A run that decided nothing leaves the last real verdict standing.
    #[test]
    fn the_last_real_verdict_stands_until_another_one_replaces_it() {
        let mut history = vec![
            run("gemma4-e4b", "Vulkan", 64.3, Some("graphics card")),
            run("gemma4-e4b", "Vulkan", 11.3, None),
            run("gemma4-e2b", "Vulkan", 30.0, Some("processor")),
            BenchmarkResult { selected_model_id: "gemma4-e4b".into(), error: Some("Model load failed".into()), ..Default::default() },
        ];
        assert_eq!(last_verdict(&history, "gemma4-e4b", TEST_HW, NOW), Some(true));
        assert_eq!(last_verdict(&history, "gemma4-e2b", TEST_HW, NOW), Some(false));
        assert_eq!(last_verdict(&history, "mellum", TEST_HW, NOW), None);
        history.push(run("gemma4-e4b", "Vulkan", 20.0, Some("processor")));
        assert_eq!(last_verdict(&history, "gemma4-e4b", TEST_HW, NOW), Some(false));
    }

    /// A verdict from over 30 days ago, another version, or changed hardware is stale.
    #[test]
    fn an_old_verdict_or_changed_hardware_or_version_is_stale() {
        let week_old = BenchmarkResult { timestamp: NOW - 7 * 86_400, ..run("gemma4-e4b", "Vulkan", 9.0, Some("processor")) };
        assert_eq!(last_verdict(&[week_old], "gemma4-e4b", TEST_HW, NOW), Some(false));
        let stale = BenchmarkResult { timestamp: NOW - 31 * 86_400, ..run("gemma4-e4b", "Vulkan", 9.0, Some("processor")) };
        assert_eq!(last_verdict(&[stale], "gemma4-e4b", TEST_HW, NOW), None);
        let other_ver = BenchmarkResult { app_version: "0.1.46".into(), ..run("gemma4-e4b", "Vulkan", 9.0, Some("processor")) };
        assert_eq!(last_verdict(&[other_ver], "gemma4-e4b", TEST_HW, NOW), None);
        let upgraded_gpu = HardwareStamp { gpu_vram_gb: 12, ..TEST_HW };
        let old_hw = run("gemma4-e4b", "Vulkan", 9.0, Some("processor"));
        assert_eq!(last_verdict(&[old_hw], "gemma4-e4b", upgraded_gpu, NOW), None);
    }
}

#[cfg(test)]
mod manual {
    /// Manual engine-compat + speed check for a specific GGUF. Ignored by
    /// default (loads ~5 GB). Run with:
    ///   cargo test --release --lib manual::bench_lfm25 -- --ignored --nocapture
    #[test]
    #[ignore = "manual: needs LFM2.5 GGUF in C:\\models, loads ~5GB"]
    fn bench_lfm25() {
        let path = "C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf";
        let r = super::run_benchmark(path);
        println!("=== LFM2.5-8B-A1B benchmark ===");
        println!("  error:   {:?}", r.error);
        println!("  load_ms: {:?}", r.model_load_ms);
        println!("  prefill: {:?} tok/s", r.prefill_tok_per_sec);
        println!("  decode:  {:?} tok/s", r.decode_tok_per_sec);
        assert!(
            r.error.is_none(),
            "engine could not run LFM2.5: {:?}",
            r.error
        );
        assert!(r.decode_tok_per_sec.is_some(), "no decode speed measured");
    }

    /// Head-to-head for the tier decision: Llama 3.2 3B is the proposed engine
    /// for 8 GB machines (and 16 GB ones too slow for Gemma), Gemma 4 E4B for
    /// everything above. Run it on the hardware you are deciding FOR — the
    /// answer is a property of the machine, not of the models.
    ///
    ///   cargo test --release --lib manual::bench_llama_vs_gemma -- --ignored --nocapture
    ///
    /// Sequential by design: ~6 GB of weights between them, and loading both at
    /// once on the machine this decision is about would just measure swapping.
    ///
    /// Measured 2026-08-09, 16 GB CPU-only laptop, ~7.9 GB free, 3 runs:
    ///
    ///   decode   Llama 11.0-13.5 tok/s   Gemma 7.7-9.1 tok/s   ~1.5x
    ///   prefill  Llama 17-20 tok/s       Gemma 14-17 tok/s     ~1.1x
    ///   load     Llama ~2.5 s            Gemma ~10 s           ~4x
    ///
    /// Read it carefully: with memory to spare Llama is about 1.5x on
    /// generation, NOT the 2x it feels like — that impression comes from load
    /// time, where it really is ~4x and is the first thing anyone notices.
    ///
    /// This run had room for both. The small-RAM tier rule does not rest on
    /// these numbers: on 8 GB Gemma barely fits beside the OS, so the honest
    /// comparison there is "works" against "pages", which no ratio captures.
    /// Re-run this ON a genuinely small machine before treating 1.5x as the
    /// argument for anything.
    #[test]
    #[ignore = "manual: needs both GGUFs in C:\\models, loads ~6GB in total"]
    fn bench_llama_vs_gemma() {
        const CANDIDATES: [(&str, &str); 2] = [
            (
                "Llama 3.2 3B",
                "C:/models/Llama-3.2-3B-Instruct-Q4_K_M.gguf",
            ),
            (
                "Gemma 4 E4B",
                "C:/models/gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf",
            ),
        ];

        let mut results = Vec::new();
        for (name, path) in CANDIDATES {
            if !std::path::Path::new(path).exists() {
                println!("SKIP {name}: {path} not present");
                continue;
            }
            let r = super::run_benchmark(path);
            println!(
                "{name:<14} load {:>6} ms | prefill {:>6.1} tok/s | decode {:>5.2} tok/s | {} | err={:?}",
                r.model_load_ms.unwrap_or(0),
                r.prefill_tok_per_sec.unwrap_or(0.0),
                r.decode_tok_per_sec.unwrap_or(0.0),
                r.acceleration_mode,
                r.error,
            );
            results.push((name, r));
        }

        if results.len() == 2 {
            let decode = |i: usize| results[i].1.decode_tok_per_sec.unwrap_or(0.0);
            let prefill = |i: usize| results[i].1.prefill_tok_per_sec.unwrap_or(0.0);
            println!();
            println!(
                "decode:  {} is {:.2}x {}",
                results[0].0,
                decode(0) / decode(1).max(0.0001),
                results[1].0
            );
            println!(
                "prefill: {} is {:.2}x {}",
                results[0].0,
                prefill(0) / prefill(1).max(0.0001),
                results[1].0
            );
        }

        assert!(!results.is_empty(), "no model was benchmarked");
    }
}
