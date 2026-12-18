//! Measure the engine's grammar-constrained router — the fallback for messages
//! the learned router declines — before anything is wired to it.
//!
//!     cargo run --release --example measure_route_fallback --manifest-path src-tauri/Cargo.toml -- <model.gguf> [limit] [start]
//!
//! Set ROUTE_TRACE=1 to print each message before it runs — how a crash inside
//! llama.cpp is pinned to the message that caused it.
//!
//! Runs `inference::classify_route_with` exactly as the app would call it over
//! every labelled message in `scripts/routing/dataset.tsv` and `testset.tsv`.
//! The engine was never trained on any of them, so the whole corpus is a fair
//! exam for it (unlike for the learned router, which was).
//!
//! It reports three things, because they answer different questions:
//!
//!   * accuracy on EVERYTHING — how good the engine is at routing at all;
//!   * accuracy on what the shipped router DECLINES — what the fallback would
//!     actually receive. The router saw these in training and still refused
//!     them, so they are the hardest messages there are: a conservative number;
//!   * which WAY it is wrong. The two mistakes cost different things: calling a
//!     live question CHAT gives a stale answer, calling an ordinary one SEARCH
//!     makes someone wait 30-70 seconds for a worse one.
//!
//! Plus the time per call, which is the whole cost of the fallback.
//!
//! This build is CPU-only unless compiled with `--features vulkan`, so the times
//! are the processor's.

use app_lib::inference::{classify_route_prompt, RoutePrompt, RouteTiming};
use app_lib::routing::{classify, Route, CONFIDENCE_FLOOR};
use std::time::{Duration, Instant};

struct Example {
    route: Route,
    lang: String,
    text: String,
}

fn read_tsv(path: &str) -> Vec<Example> {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("could not read {path}: {e}"));
    raw.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let route = Route::from_label(parts.next()?)?;
            let lang = parts.next()?.trim().to_string();
            let text = parts.next()?.trim().to_string();
            (!text.is_empty()).then_some(Example { route, lang, text })
        })
        .collect()
}

/// The only decision that reaches the web: search, or not. CHAT and CODE both
/// mean "answer here", so for the web they are the same answer.
#[derive(Default)]
struct WebScore {
    /// Needed the web and got it.
    hits: usize,
    /// Needed the web and did not get it — a stale answer.
    misses: usize,
    /// Did not need the web and got it anyway — 30-70 s of waiting for nothing.
    false_searches: usize,
    /// Did not need it and did not get it.
    quiet: usize,
}

impl WebScore {
    fn add(&mut self, needed: bool, searched: bool) {
        match (needed, searched) {
            (true, true) => self.hits += 1,
            (true, false) => self.misses += 1,
            (false, true) => self.false_searches += 1,
            (false, false) => self.quiet += 1,
        }
    }
    fn show(&self) -> String {
        let needed = self.hits + self.misses;
        let searched = self.hits + self.false_searches;
        let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
        format!(
            "finds {}/{} lookups ({:.0}%), {} ordinary messages sent to the web ({:.0}% of its searches right)",
            self.hits,
            needed,
            pct(self.hits, needed),
            self.false_searches,
            pct(self.hits, searched)
        )
    }
}

/// Today's decision, no model: the rules plus keyword lists alone (what a
/// message the router declines gets now — the bar a fallback must clear), and
/// with the router in front (which trained on these same messages, so that
/// line flatters it).
fn run_baseline(examples: &[Example]) {
    use app_lib::commands::web_decision_for_measurement;
    let mut lists = WebScore::default();
    let mut with_router = WebScore::default();
    let mut missed = Vec::new();
    let mut wasted = Vec::new();
    for example in examples {
        let needed = example.route == Route::Search;
        let by_lists = web_decision_for_measurement(&example.text, false);
        lists.add(needed, by_lists);
        with_router.add(needed, web_decision_for_measurement(&example.text, true));
        let line = example.text.chars().take(90).collect::<String>();
        match (needed, by_lists) {
            (true, false) => missed.push(line),
            (false, true) => wasted.push(line),
            _ => {}
        }
    }
    println!("\nToday's web decision, {} messages", examples.len());
    println!("  rules + keyword lists:     {}", lists.show());
    println!("  router + rules + lists:    {}   (router trained on these)", with_router.show());
    println!("\n  lists missed ({}):", missed.len());
    for line in &missed {
        println!("    {line}");
    }
    println!("\n  lists searched for nothing ({}):", wasted.len());
    for line in &wasted {
        println!("    {line}");
    }
}

#[derive(Default)]
struct Tally {
    right: usize,
    total: usize,
}

impl Tally {
    fn add(&mut self, right: bool) {
        self.total += 1;
        if right {
            self.right += 1;
        }
    }
    fn show(&self) -> String {
        if self.total == 0 {
            return "—".to_string();
        }
        format!(
            "{}/{} ({:.0}%)",
            self.right,
            self.total,
            100.0 * self.right as f64 / self.total as f64
        )
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: measure_route_fallback <model.gguf> [limit]");
    let limit: usize = args.next().map(|n| n.parse().expect("limit must be a number")).unwrap_or(usize::MAX);
    let start: usize = args.next().map(|n| n.parse().expect("start must be a number")).unwrap_or(0);
    let trace = std::env::var_os("ROUTE_TRACE").is_some();

    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/routing");
    let mut examples = read_tsv(&format!("{root}/dataset.tsv"));
    examples.extend(read_tsv(&format!("{root}/testset.tsv")));
    // ROUTE_SET=image (or entity, …) scores that held-out file instead —
    // scripts/routing/<set>-heldout.tsv, never trained on.
    if let Ok(set) = std::env::var("ROUTE_SET") {
        examples = read_tsv(&format!("{root}/{set}-heldout.tsv"));
    }
    examples.truncate(limit);
    let examples: Vec<Example> = examples.into_iter().skip(start).collect();

    if model_path == "baseline" {
        run_baseline(&examples);
        return;
    }

    let load_started = Instant::now();
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let n_ctx = 4_096;
    // ROUTE_PROMPT=v1|lean|rich picks the prompt under test (default v1).
    let prompt = match std::env::var("ROUTE_PROMPT").as_deref() {
        Ok("lean") => RoutePrompt::Lean,
        Ok("rich") => RoutePrompt::Rich,
        _ => RoutePrompt::V1,
    };
    let today = app_lib::inference::today_for_prompt();
    println!("prompt {prompt:?}, today \"{today}\"");
    eprintln!(
        "loaded {} in {:.1}s ({}), {} messages",
        model_path,
        load_started.elapsed().as_secs_f64(),
        loaded.acceleration.label(),
        examples.len()
    );

    let mut all = Tally::default();
    let mut web = WebScore::default();
    let mut declined = Tally::default();
    let mut by_route = [Tally::default(), Tally::default(), Tally::default(), Tally::default()];
    let mut by_lang: std::collections::BTreeMap<String, Tally> = Default::default();
    // confusion[truth][answer]; answer index 4 = unparseable / error.
    let mut confusion = [[0usize; 5]; 4];
    let mut times: Vec<Duration> = Vec::new();
    let mut phases: Vec<RouteTiming> = Vec::new();
    // Messages whose prompt tokenizes differently when read in two parts —
    // on those the cached path would show the model a different prompt.
    let mut split_mismatches: Vec<String> = Vec::new();
    let mut wrong: Vec<String> = Vec::new();

    let index = |r: Route| match r {
        Route::Chat => 0,
        Route::Search => 1,
        Route::Code => 2,
        Route::Image => 3,
    };

    for (i, example) in examples.iter().enumerate() {
        if trace {
            eprintln!("TRACE {} {}", start + i, example.text);
        }
        if !app_lib::inference::route_prompt_splits_cleanly(
            &loaded.model,
            &model_path,
            prompt,
            &today,
            &example.text,
        ) {
            split_mismatches.push(example.text.chars().take(90).collect::<String>());
        }
        let router_decides = classify(&example.text).is_some();
        let started = Instant::now();
        let answer = classify_route_prompt(
            loaded.backend,
            &loaded.model,
            &model_path,
            &example.text,
            n_ctx,
            prompt,
            &today,
        )
            .map(|(label, timing)| {
                phases.push(timing);
                label
            });
        times.push(started.elapsed());

        let parsed = answer.as_ref().ok().and_then(|raw| Route::from_label(raw));
        let right = parsed == Some(example.route);
        all.add(right);
        web.add(example.route == Route::Search, parsed == Some(Route::Search));
        if !router_decides {
            declined.add(right);
        }
        by_route[index(example.route)].add(right);
        by_lang.entry(example.lang.clone()).or_default().add(right);
        confusion[index(example.route)][parsed.map(index).unwrap_or(4)] += 1;
        if !right {
            let got = match &answer {
                Ok(raw) => format!("{raw:?}"),
                Err(e) => format!("error: {e}"),
            };
            wrong.push(format!(
                "  {:6} -> {:10} {}{}",
                example.route.label(),
                got,
                if router_decides { "" } else { "[router declined] " },
                example.text.chars().take(90).collect::<String>()
            ));
        }
        if (i + 1) % 50 == 0 {
            eprintln!("  {}/{} … {}", i + 1, examples.len(), all.show());
        }
    }

    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let mean = times.iter().map(|d| ms(*d)).sum::<f64>() / times.len().max(1) as f64;
    let pick = |q: f64| ms(times[((times.len() - 1) as f64 * q) as usize]);

    println!("\nEngine router (grammar-constrained), {}", model_path);
    println!("  everything:                 {}", all.show());
    println!("  web decision:               {}", web.show());
    println!(
        "  what the router declines:   {}   (router floor {CONFIDENCE_FLOOR})",
        declined.show()
    );
    println!(
        "  by truth: CHAT {}  SEARCH {}  CODE {}  IMAGE {}",
        by_route[0].show(),
        by_route[1].show(),
        by_route[2].show(),
        by_route[3].show()
    );
    for (lang, tally) in &by_lang {
        println!("  {lang}: {}", tally.show());
    }
    println!("\n  confusion (rows = truth, columns = engine said)");
    println!("            CHAT  SEARCH  CODE  IMAGE  none");
    for (row, label) in ["CHAT", "SEARCH", "CODE", "IMAGE"].iter().enumerate() {
        let c = confusion[row];
        println!("    {label:6}  {:5} {:7} {:5} {:6} {:5}", c[0], c[1], c[2], c[3], c[4]);
    }
    println!(
        "\n  time per call: mean {mean:.0} ms, median {:.0} ms, p90 {:.0} ms, max {:.0} ms",
        pick(0.5),
        pick(0.9),
        pick(1.0)
    );
    if !phases.is_empty() {
        let n = phases.len() as f64;
        let avg = |f: &dyn Fn(&RouteTiming) -> f64| phases.iter().map(f).sum::<f64>() / n;
        let setup = avg(&|t| ms(t.setup));
        let read = avg(&|t| ms(t.read));
        let answer = avg(&|t| ms(t.answer));
        let total = setup + read + answer;
        println!(
            "  where it goes (mean): setup {setup:.0} ms ({:.0}%), reading {read:.0} ms ({:.0}%), answering {answer:.0} ms ({:.0}%)",
            100.0 * setup / total,
            100.0 * read / total,
            100.0 * answer / total
        );
        println!(
            "  prompt {:.0} tokens on average ({:.0} restored, not read), label {:.1} tokens",
            avg(&|t| t.prompt_tokens as f64),
            avg(&|t| t.reused_tokens as f64),
            avg(&|t| t.answer_tokens as f64)
        );
    }
    println!(
        "  prompt split: {} of {} messages tokenize differently in two parts",
        split_mismatches.len(),
        examples.len()
    );
    for line in &split_mismatches {
        println!("    {line}");
    }
    println!("\n  wrong ({}):", wrong.len());
    for line in &wrong {
        println!("{line}");
    }
}
