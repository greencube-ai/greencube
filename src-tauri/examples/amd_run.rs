//! GreenCube AMD test for friends' Windows PCs (test only, never in the repo).
//! Double-click: fetches NVIDIA's engine the way the app does, then answers the same questions
//! with it and with the engine GreenCube uses today, taking turns. One text file comes out.
use app_lib::{commands, engine_backends, inference, models, runtime};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

struct Log;
impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Info }
    fn log(&self, r: &log::Record) { if self.enabled(r.metadata()) { eprintln!("[{}] {}", r.level(), r.args()); } }
    fn flush(&self) {}
}
static LOG: Log = Log;

const SHORT: [(&str, &str); 4] = [
    ("chat", "Explain how vaccines train the immune system, in about 150 words."),
    ("spanish", "Explica cómo funciona la fotosíntesis en unas 150 palabras."),
    ("code", "Rename the variable `items` to `records` everywhere in this Python function and return the whole function:\n\ndef summarise(items):\n    total = 0\n    longest = ''\n    for item in items:\n        total += item['price'] * item['count']\n        if len(item['name']) > len(longest):\n            longest = item['name']\n    average = total / len(items) if items else 0\n    cheapest = min(items, key=lambda i: i['price']) if items else None\n    return {'total': total, 'average': average, 'longest': longest, 'cheapest': cheapest, 'count': len(items)}\n"),
    ("rewrite", "Change this paragraph from present tense to past tense and change nothing else:\n\nThe river rises in the mountains and flows through three towns before it reaches the sea. Farmers on both banks take water from it in spring, and the mills use it in autumn. When the snow melts early, the river floods the lower fields, and the families who live there move their animals to the hills. The council builds a new wall every ten years, but the water always finds a way around it.\n"),
];

/// A long document with one fact to find: about 12,000 tokens, the same on every PC.
fn long_document() -> String {
    let places = ["harbour", "library", "station", "market", "school", "bakery", "museum", "garden", "theatre", "bridge"];
    let things = ["lamps", "chairs", "maps", "bells", "crates", "ropes", "books", "clocks", "boats", "signs"];
    let mut text = String::from("Read these notes and answer the question at the end.\n\n");
    for i in 1..=330usize {
        let (p, t, n) = (places[i * 7 % 10], things[(i * 3 + i / 10) % 10], i * 37 % 89 + 3);
        text.push_str(&format!("Note {i}. On day {i} the {p} received {n} {t}, and the keeper wrote down that {} of them were repaired before the evening.\n", n / 2));
        if i == 214 { text.push_str("The keeper also wrote that the spare key is kept under the blue flowerpot.\n"); }
    }
    text.push_str("\nQuestion: where is the spare key kept? Answer in one sentence.");
    text
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("get") => get(),
        Some("run") => run(&args[2], args[3] == "long"),
        Some("fresh") => { std::env::set_var("FRESH", &args[3]); run(&args[2], false) }
        _ => everything(),
    }
}

/// Child: the app's own download.
fn get() {
    let _ = log::set_logger(&LOG).map(|_| log::set_max_level(log::LevelFilter::Info));
    if let Err(why) = app_lib::cuda_check::runs_here() { println!("NOT HERE: {why}"); return; }
    let pack = engine_backends::CUDA_PACK.as_ref().expect("pack");
    if pack.installed() { println!("already here"); return; }
    engine_backends::fetch_cuda_engine_in_background();
    let part = pack.dir().parent().unwrap().join(format!("{}.zip.part", pack.folder));
    let (t, mut seen, mut quiet) = (Instant::now(), 0, Instant::now());
    while !pack.installed() {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let now = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if now != seen { seen = now; quiet = Instant::now(); eprint!("\r   {} of {} MB   ", now / 1_000_000, pack.bytes / 1_000_000); }
        if quiet.elapsed().as_secs() > 180 { println!("FAILED: nothing happened for 3 minutes"); return; }
    }
    println!("fetched in {:.0} s", t.elapsed().as_secs_f64());
}

#[repr(C)]
#[derive(Default)]
struct Pmc { cb: u32, faults: u32, rest: [usize; 8] }
#[link(name = "kernel32")]
unsafe extern "system" { fn K32GetProcessMemoryInfo(p: isize, m: *mut Pmc, cb: u32) -> i32; fn GetCurrentProcess() -> isize; }
/// (page faults so far, MB in the working set)
fn faults() -> (u32, usize) {
    let mut m = Pmc { cb: std::mem::size_of::<Pmc>() as u32, ..Default::default() };
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb); }
    (m.faults, m.rest[1] >> 20)
}
/// TOUCH=1: read one byte of every page of the engine's file, on all cores, before the first question.
fn touch_file_pages() {
    use windows::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_MAPPED};
    let (mut at, mut region, mut parts, t) = (0usize, MEMORY_BASIC_INFORMATION::default(), Vec::new(), Instant::now());
    unsafe { while VirtualQuery(Some(at as *const _), &mut region, std::mem::size_of_val(&region)) != 0 {
        if region.Type == MEM_MAPPED && region.State == MEM_COMMIT && region.RegionSize >= 16 << 20 {
            let (a, n) = (region.BaseAddress as usize, region.RegionSize);
            parts.extend((0..n).step_by(8 << 20).map(|o| (a + o, (8usize << 20).min(n - o))));
        }
        at = region.BaseAddress as usize + region.RegionSize;
    } }
    let next = AtomicU64::new(0);
    std::thread::scope(|s| for _ in 0..8 { s.spawn(|| loop {
        let Some((a, n)) = parts.get(next.fetch_add(1, Ordering::Relaxed) as usize) else { break };
        for o in (0..*n).step_by(4096) { unsafe { std::ptr::read_volatile((a + o) as *const u8); } }
    }); });
    println!("touched {} MB in {:.2} s", parts.iter().map(|p| p.1).sum::<usize>() >> 20, t.elapsed().as_secs_f64());
}

/// Child: one start of the engine, as the app starts it.
fn run(path: &str, long: bool) {
    let _ = log::set_logger(&LOG).map(|_| log::set_max_level(log::LevelFilter::Info));
    let t = Instant::now();
    let loaded = match runtime::load_model(path) { Ok(l) => l, Err(e) => { println!("LOAD FAILED: {e}"); std::process::exit(3) } };
    inference::load_mtp_companion(loaded.backend, &loaded.model, path, loaded.acceleration != runtime::AccelerationMode::Cpu);
    let window = commands::ctx_size_for(path);
    let engine = engine_backends::gpu_engine().map(|e| e.label()).unwrap_or("none");
    println!("engine {engine}, {}, window {window}, loaded in {:.1} s", loaded.acceleration.label(), t.elapsed().as_secs_f64());
    if std::env::var("TOUCH").is_ok() { touch_file_pages(); }
    let ask = |name: &str, text: &str, max: u32| {
        let (f0, mut t33) = (faults().0, 0.0f64);
        let prompt = commands::chat_prompt_for_bench(&loaded.model, path, text, window);
        let (t0, mut first, mut last, mut n, mut answer) = (Instant::now(), None, 0.0f64, 0usize, String::new());
        let end = inference::generate_streaming(loaded.backend, &loaded.model, &prompt, max, window, None, |p| {
            last = t0.elapsed().as_secs_f64(); first.get_or_insert(last); n += 1; if n == 33 { t33 = last; } answer.push_str(&p); true
        });
        let first: f64 = first.unwrap_or(0.0);
        if name != "warm" {
            println!("{name}: {:.1} tokens/s, {n} tokens, first word {first:.2} s, read {} tokens{}", n.saturating_sub(1) as f64 / (last - first).max(0.001),
                inference::last_tokens_read(), end.as_ref().err().map(|e| format!(", ERROR {e}")).unwrap_or_default());
            if t33 > 0.0 && n > 40 { println!("   first 32: {:.1} tokens/s, the rest {:.1}", 32.0 / (t33 - first), (n - 33) as f64 / (last - t33)); }
            println!("   page faults {}, working set {} MB", faults().0 - f0, faults().1);
            println!("   A: {}", answer.trim().replace('\n', "\n      "));
        } else {
            // On a card without ready-made code the driver compiles it here: minutes, the first time.
            println!("first answer after this start: {:.1} s{}", t0.elapsed().as_secs_f64(), end.as_ref().err().map(|e| format!(", ERROR {e}")).unwrap_or_default());
        }
    };
    ask("warm", "Say hi", 16);
    if let Ok(file) = std::env::var("FRESH") {
        for block in std::fs::read_to_string(file).expect("questions").replace("\r\n", "\n").split("\n=====\n") {
            let (name, text) = block.split_once('\n').expect("name"); ask(name.trim(), text.trim(), 200);
        }
        return;
    }
    for (name, text) in SHORT { ask(name, text, 300); }
    if long { ask("long document", &long_document(), 60); }
}

struct Report { file: std::fs::File, hide: Vec<String> }
impl Report {
    /// The file never holds the person's name or their folders.
    fn clean(&self, text: &str) -> String { self.hide.iter().fold(text.to_string(), |t, h| t.replace(h.as_str(), "...")) }
    fn say(&mut self, text: &str) { let t = self.clean(text); println!("{t}"); let _ = writeln!(self.file, "{t}"); }
    fn note(&mut self, text: &str) { let t = self.clean(text); let _ = writeln!(self.file, "{t}"); }
}

fn smi(what: &str) -> String {
    Command::new("nvidia-smi").args([&format!("--query-gpu={what}"), "--format=csv,noheader,nounits"]).stdin(Stdio::null()).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().replace("\r\n", " + ")).unwrap_or_else(|_| "no nvidia-smi".into())
}

/// One child, its output into the report, and the most card memory in use meanwhile.
fn child(report: &mut Report, title: &str, args: &[&str], show: bool) -> (bool, String) {
    report.say(&format!("\n== {title}"));
    let (done, most) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)));
    let (d, m) = (done.clone(), most.clone());
    let before = smi("memory.used");
    let watch = std::thread::spawn(move || while !d.load(Ordering::Relaxed) {
        if let Some(v) = smi("memory.used").split(" + ").filter_map(|x| x.trim().parse::<u64>().ok()).max() { m.fetch_max(v, Ordering::Relaxed); }
        std::thread::sleep(std::time::Duration::from_millis(1500));
    });
    let mut p = Command::new(std::env::current_exe().unwrap()).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(if show { Stdio::inherit() } else { Stdio::piped() }).spawn().expect("start");
    let err = p.stderr.take().map(|e| std::thread::spawn(move || std::io::BufReader::new(e).split(b'\n').map_while(Result::ok).map(|l| String::from_utf8_lossy(&l).trim_end().to_string()).collect::<Vec<_>>()));
    let mut out = String::new();
    for line in std::io::BufReader::new(p.stdout.take().unwrap()).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line).trim_end().to_string();
        report.say(&format!("   {line}")); out.push_str(&line); out.push('\n');
    }
    let end = p.wait().expect("wait");
    done.store(true, Ordering::Relaxed); let _ = watch.join();
    if args[0] == "run" { report.say(&format!("   card memory: {before} MB before, {} MB at most", most.load(Ordering::Relaxed))); }
    if !end.success() { report.say(&format!("   STOPPED BY ITSELF, code {:#x}", end.code().unwrap_or(-1))); }
    let lines = err.and_then(|e| e.join().ok()).unwrap_or_default();
    for l in worth_keeping(&lines, end.success()) { report.note(&format!("      | {l}")); }
    (end.success(), out)
}

/// The engine's own log is thousands of lines a run: keep what says where it ran and what went wrong, once each.
/// After a crash, also the last lines before it.
fn worth_keeping(lines: &[String], ended_well: bool) -> Vec<String> {
    const APP: [&str; 14] = ["Graphics engine", "CUDA", "Loaded model", "Auto-Fit", "Skipping", "Window cost", "Inference context", "drafter loaded",
        "speculative stats", "Not using", "no card", "Graphics:", "Conversation window", "processor only"];
    const ENGINE: [&str; 9] = ["load_backend", "offloaded", "ggml_cuda_init", "Device ", "error", "failed", "out of memory", "CUDA error", "not enough"];
    let mut kept: Vec<String> = Vec::new();
    for l in lines {
        let app = l.starts_with("[INFO]") || l.starts_with("[WARN]") || l.starts_with("[ERROR]");
        let keep = if app { !l.starts_with("[INFO]") || APP.iter().any(|w| l.contains(w)) } else { ENGINE.iter().any(|w| l.contains(w)) };
        if keep && !kept.contains(l) && kept.len() < 60 { kept.push(l.clone()); }
    }
    if !ended_well {
        kept.push("(last lines before it stopped)".into());
        let tail: Vec<&String> = lines.iter().filter(|l| !l.contains("llama_graph_n_input_tensors") && !l.contains("create_tensor")).collect();
        kept.extend(tail[tail.len().saturating_sub(40)..].iter().map(|l| l.to_string()));
    }
    kept
}

fn fetch(url: &str, to: &Path) -> bool {
    if to.is_file() { return true; }
    let part = to.with_extension("part");
    Command::new("curl.exe").args(["-L", "--fail", "-C", "-", "-o"]).arg(&part).arg(url).status().is_ok_and(|s| s.success()) && std::fs::rename(&part, to).is_ok()
}

fn everything() {
    let here = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() % 100_000).unwrap_or(0);
    let name = format!("nvidia-test-{stamp}.txt");
    let file = std::fs::File::create(here.join(&name)).expect("Unzip the folder first, then start it again from there.");
    let mut hide: Vec<String> = [Some(here.display().to_string()), std::env::var("USERPROFILE").ok(), std::env::var("COMPUTERNAME").ok(), std::env::var("USERNAME").ok()].into_iter().flatten().filter(|h| h.len() > 2).collect();
    hide.sort_by_key(|h| std::cmp::Reverse(h.len()));
    let mut r = Report { file, hide };
    r.say("GreenCube NVIDIA test 2, 22 Dec 2026");
    let mut sys = sysinfo::System::new_all(); sys.refresh_all();
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    r.say(&format!("Computer: {cpu}, {} threads, {} GB RAM ({} GB free), Windows {}", sys.cpus().len(), sys.total_memory() >> 30, sys.available_memory() >> 30, sysinfo::System::os_version().unwrap_or_default()));
    r.say(&format!("Card: {} (name, driver, MB, MB in use, C)", smi("name,driver_version,memory.total,memory.used,temperature.gpu")));
    if sys.processes().values().any(|p| p.name().to_lowercase().starts_with("greencube")) { r.say("GreenCube is open: please close it (also by the clock) and start this again."); finish(&name); return; }

    let pack = engine_backends::CUDA_PACK.as_ref().expect("pack");
    let count = pack.dir().parent().unwrap().join(format!("{}.starts", pack.folder));
    let _ = std::fs::remove_file(&count);
    let cuda = child(&mut r, "NVIDIA's engine (771 MB, only the first time)", &["get"], true).0 && pack.installed();
    if !cuda { r.say("NVIDIA's engine is not used on this computer; only today's engine runs."); }

    let folder = models::models_dir();
    let mut found: Vec<PathBuf> = ["gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf", "gemma-4-E2B-it-Q4_K_M.gguf"].iter().map(|f| folder.join(f)).filter(|p| p.is_file()).collect();
    if found.is_empty() {
        r.say("\nGetting a small AI model to test with (3.2 GB, only the first time)");
        let (model, helper) = (here.join("gemma-4-E2B-it-Q4_K_M.gguf"), models::mtp_companion_asset("gemma4-e2b").unwrap());
        if !fetch("https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf", &model) { r.say("The download failed. Start the test again to go on."); finish(&name); return; }
        let _ = fetch(helper.1, &here.join(helper.0));
        found.push(model);
    }
    for model in &found {
        let path = model.to_string_lossy().to_string();
        let short = model.file_name().unwrap().to_string_lossy().to_string();
        for round in 1..=2 {
            let length = if round == 1 { "long" } else { "short" };
            let order = if round == 1 { [true, false] } else { [false, true] };
            for nvidia in order {
                if nvidia && !cuda { continue; }
                // Today's engine: the app's own note that NVIDIA's one failed twice.
                if !nvidia && cuda { let _ = std::fs::write(&count, format!("{} 2", env!("CARGO_PKG_VERSION"))); }
                let what = if nvidia { "NVIDIA's engine" } else { "today's engine" };
                let ok = child(&mut r, &format!("{short}, {what}, round {round}"), &["run", &path, length], false).0;
                if nvidia && !ok {
                    r.say(&format!("   the app's note after that: {}", std::fs::read_to_string(&count).unwrap_or_else(|_| "none".into())));
                    for again in ["second start", "third start: the app should use today's engine by itself"] { child(&mut r, &format!("{short}, {again}"), &["run", &path, "short"], false); }
                }
                let _ = std::fs::remove_file(&count);
            }
        }
    }
    r.say("\nDONE");
    finish(&name);
}

fn finish(name: &str) {
    println!("\nPlease send Hector the file {name} from this folder. Press Enter to close.");
    let _ = std::io::stdin().lock().read_line(&mut String::new());
}
