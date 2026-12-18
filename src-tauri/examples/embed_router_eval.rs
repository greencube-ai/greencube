//! Would an embedding model route messages better than the learned router?
//!
//! For each embedding GGUF: embed every training message (scripts/routing/
//! dataset.tsv), fit a small softmax classifier on the vectors, and score it
//! on messages it never saw — 5-fold cross-validation over the training set,
//! then the real-message test set, the picture held-out set and any extra
//! held-out files given. The shipped router is scored on the same files.
//! Reported: accuracy, how much it is sure enough to decide (confidence >=
//! the router's floor), accuracy on what it decides, and ms per message.
//!
//! embed_router_eval <repo>/scripts/routing <model.gguf>=<prefix> … [-- extra-heldout.tsv …]
//! The prefix is what the model expects before a query ("query: " for e5,
//! "task: classification | query: " for EmbeddingGemma, "" for Granite).
//!
//! WRITE_WEIGHTS=<path.rs> writes the FIRST model's classifier, trained on the
//! whole training set, as the app's `embed_router_weights.rs`.

use app_lib::llm_text::ModelText;
use app_lib::routing::{Route, CONFIDENCE_FLOOR};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use app_lib::llm_text::AddBos;
use llama_cpp_2::model::LlamaModel;
use std::time::Instant;

const ROUTES: [Route; 4] = [Route::Chat, Route::Search, Route::Code, Route::Image];

struct Example {
    route: usize,
    lang: String,
    text: String,
}

fn read_tsv(path: &str) -> Vec<Example> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("could not read {path}: {e}"))
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.splitn(3, '\t');
            let label = parts.next()?.trim();
            let lang = parts.next()?.trim().to_string();
            let text = parts.next()?.trim().to_string();
            let route = ROUTES.iter().position(|r| r.label() == label)?;
            Some(Example { route, lang, text })
        })
        .collect()
}

/// This process's memory in MB, to see what loading an embedding model costs.
fn rss_mb() -> f64 {
    let mut sys = sysinfo::System::new();
    let pid = sysinfo::get_current_pid().expect("pid");
    sys.refresh_process(pid);
    sys.process(pid).map(|p| p.memory() as f64 / 1_048_576.0).unwrap_or(0.0)
}

fn embed_all(backend: &LlamaBackend, path: &str, prefix: &str, texts: &[&str]) -> (Vec<Vec<f32>>, f64) {
    let before = rss_mb();
    let model = LlamaModel::load_from_file(backend, path, &LlamaModelParams::default().with_n_gpu_layers(0))
        .expect("load embedding model");
    let params = LlamaContextParams::default()
        .with_n_ctx(std::num::NonZeroU32::new(512))
        .with_n_batch(512)
        .with_n_ubatch(512)
        .with_embeddings(true);
    let mut ctx = model.new_context(backend, params).expect("context");
    let started = Instant::now();
    let mut out = Vec::with_capacity(texts.len());
    for text in texts {
        let tokens = model.str_to_token(&format!("{prefix}{text}"), AddBos::Always).expect("tokenize");
        let tokens = &tokens[..tokens.len().min(510)];
        ctx.clear_kv_cache();
        let mut batch = LlamaBatch::new(tokens.len(), 1);
        for (i, &t) in tokens.iter().enumerate() {
            batch.add(t, i as i32, &[0], true).expect("batch");
        }
        if ctx.decode(&mut batch).is_err() {
            ctx.encode(&mut batch).expect("encode");
        }
        let v = ctx.embeddings_seq_ith(0).expect("pooled embedding").to_vec();
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        out.push(v.iter().map(|x| x / norm).collect());
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0 / texts.len().max(1) as f64;
    if texts.len() > 100 {
        println!("memory while loaded: +{:.0} MB", rss_mb() - before);
    }
    (out, ms)
}

/// Softmax regression, full batch. Small data, so plain gradient descent.
struct Classifier {
    w: Vec<Vec<f32>>, // [route][dim+1], last is the bias
}

impl Classifier {
    fn fit(xs: &[&Vec<f32>], ys: &[usize]) -> Self {
        let dim = xs[0].len();
        let mut w = vec![vec![0.0f32; dim + 1]; ROUTES.len()];
        let (lr, decay, epochs) = (4.0f32, 1e-4f32, 400);
        for _ in 0..epochs {
            let mut grad = vec![vec![0.0f32; dim + 1]; ROUTES.len()];
            for (x, &y) in xs.iter().zip(ys) {
                let p = probs(&w, x);
                for k in 0..ROUTES.len() {
                    let g = p[k] - if k == y { 1.0 } else { 0.0 };
                    for d in 0..dim {
                        grad[k][d] += g * x[d];
                    }
                    grad[k][dim] += g;
                }
            }
            let n = xs.len() as f32;
            for k in 0..ROUTES.len() {
                for d in 0..=dim {
                    w[k][d] -= lr * (grad[k][d] / n + decay * w[k][d]);
                }
            }
        }
        Classifier { w }
    }
    fn predict(&self, x: &[f32]) -> (usize, f32) {
        let p = probs(&self.w, x);
        let (k, best) = p.iter().enumerate().fold((0, 0.0), |acc, (k, &v)| if v > acc.1 { (k, v) } else { acc });
        (k, best)
    }
}

fn probs(w: &[Vec<f32>], x: &[f32]) -> Vec<f32> {
    let dim = x.len();
    let logits: Vec<f32> = w.iter().map(|wk| wk[..dim].iter().zip(x).map(|(a, b)| a * b).sum::<f32>() + wk[dim]).collect();
    let m = logits.iter().cloned().fold(f32::MIN, f32::max);
    let e: Vec<f32> = logits.iter().map(|l| (l - m).exp()).collect();
    let s: f32 = e.iter().sum();
    e.iter().map(|v| v / s).collect()
}

/// (accuracy, share decided at the floor, accuracy on what was decided)
fn score(preds: &[(usize, f32)], ys: &[usize]) -> (f64, f64, f64) {
    let n = ys.len().max(1) as f64;
    let right = preds.iter().zip(ys).filter(|((p, _), y)| p == *y).count() as f64;
    let decided: Vec<_> = preds.iter().zip(ys).filter(|((_, c), _)| *c >= CONFIDENCE_FLOOR).collect();
    let decided_right = decided.iter().filter(|((p, _), y)| p == *y).count() as f64;
    (right / n, decided.len() as f64 / n, decided_right / decided.len().max(1) as f64)
}

/// Per language, and how many non-picture messages were sent to Images with confidence.
fn breakdown(preds: &[(usize, f32)], set: &[Example]) -> String {
    let mut parts = Vec::new();
    for lang in ["en", "es"] {
        let idx: Vec<usize> = (0..set.len()).filter(|&i| set[i].lang == lang).collect();
        if idx.is_empty() {
            continue;
        }
        let p: Vec<(usize, f32)> = idx.iter().map(|&i| preds[i]).collect();
        let y: Vec<usize> = idx.iter().map(|&i| set[i].route).collect();
        let (acc, cover, _) = score(&p, &y);
        parts.push(format!("{lang} {:.0}% right/{:.0}% decided (n={})", acc * 100.0, cover * 100.0, idx.len()));
    }
    let image = ROUTES.iter().position(|r| *r == Route::Image).unwrap();
    let false_images = preds
        .iter()
        .zip(set)
        .filter(|((p, c), e)| *p == image && *c >= CONFIDENCE_FLOOR && e.route != image)
        .count();
    format!("      {} | wrongly sent to Images: {false_images}", parts.join(" | "))
}

fn line(name: &str, (acc, cover, acc_decided): (f64, f64, f64), n: usize) -> String {
    format!(
        "{name:<26} n={n:<4} right {:>5.1}% | decides {:>5.1}% | right when deciding {:>5.1}%",
        acc * 100.0,
        cover * 100.0,
        acc_decided * 100.0
    )
}

fn write_weights(out: &std::ffi::OsStr, clf: &Classifier, path: &str, prefix: &str, n: usize) {
    let dim = clf.w[0].len() - 1;
    let file = std::path::Path::new(path).file_name().unwrap().to_string_lossy();
    let mut s = String::new();
    s.push_str("//! Embedding router weights. GENERATED — do not edit by hand.
//!
");
    s.push_str(&format!(
        "//! Produced by `examples/embed_router_eval.rs` (WRITE_WEIGHTS) from
//! scripts/routing/dataset.tsv ({n} examples), on {file}.
//! Meaningless with any other embedding model or prefix.

"
    ));
    s.push_str(&format!("pub const MODEL_FILE: &str = {file:?};
pub const PREFIX: &str = {prefix:?};
pub const DIM: usize = {dim};

"));
    s.push_str(&format!(
        "pub static BIAS: [f32; 4] = [{}];

",
        clf.w.iter().map(|w| format!("{:.6}", w[dim])).collect::<Vec<_>>().join(", ")
    ));
    s.push_str("pub static WEIGHTS: [[f32; DIM]; 4] = [
");
    for w in &clf.w {
        s.push_str("    [
");
        for chunk in w[..dim].chunks(8) {
            s.push_str("        ");
            s.push_str(&chunk.iter().map(|v| format!("{v:.6},")).collect::<Vec<_>>().join(" "));
            s.push('\n');
        }
        s.push_str("    ],
");
    }
    s.push_str("];
");
    std::fs::write(out, s).expect("write weights");
    println!("wrote {}", out.to_string_lossy());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = &args[0];
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let models: Vec<(String, String)> = args[1..split]
        .iter()
        .map(|a| match a.split_once('=') {
            Some((p, prefix)) => (p.to_string(), prefix.to_string()),
            None => (a.to_string(), String::new()),
        })
        .collect();
    let train = read_tsv(&format!("{dir}/dataset.tsv"));
    let mut tests: Vec<(String, Vec<Example>)> = vec![
        ("real messages (testset)".into(), read_tsv(&format!("{dir}/testset.tsv"))),
        ("pictures (image-heldout)".into(), read_tsv(&format!("{dir}/image-heldout.tsv"))),
    ];
    for extra in &args[(split + 1).min(args.len())..] {
        let name = std::path::Path::new(extra).file_stem().unwrap().to_string_lossy().into_owned();
        tests.push((name, read_tsv(extra)));
    }

    println!("training examples: {}", train.len());
    println!("\n-- shipped router (character patterns), floor {CONFIDENCE_FLOOR}");
    for (name, set) in &tests {
        let preds: Vec<(usize, f32)> = set
            .iter()
            .map(|e| match app_lib::routing::classify(&e.text) {
                Some((route, c)) => (ROUTES.iter().position(|r| *r == route).unwrap(), c),
                None => (usize::MAX, 0.0),
            })
            .collect();
        let ys: Vec<usize> = set.iter().map(|e| e.route).collect();
        // `classify` only answers at or above the floor, so "right" counts only decided ones.
        println!("{}", line(name, score(&preds, &ys), set.len()));
        println!("{}", breakdown(&preds, set));
    }

    let backend = LlamaBackend::init().expect("backend");
    for (path, prefix) in &models {
        let label = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().into_owned();
        println!("\n-- {label} (prefix {prefix:?})");
        let train_texts: Vec<&str> = train.iter().map(|e| e.text.as_str()).collect();
        let (train_vecs, ms) = embed_all(&backend, path, prefix, &train_texts);
        println!("{:.1} ms per message to embed, {} dimensions", ms, train_vecs[0].len());
        let ys: Vec<usize> = train.iter().map(|e| e.route).collect();

        // 5-fold cross-validation over the training set.
        let mut cv = vec![(0usize, 0.0f32); train.len()];
        for fold in 0..5 {
            let (fit_x, fit_y): (Vec<&Vec<f32>>, Vec<usize>) = train_vecs
                .iter()
                .zip(&ys)
                .enumerate()
                .filter(|(i, _)| i % 5 != fold)
                .map(|(_, (x, y))| (x, *y))
                .unzip();
            let clf = Classifier::fit(&fit_x, &fit_y);
            for (i, x) in train_vecs.iter().enumerate().filter(|(i, _)| i % 5 == fold) {
                cv[i] = clf.predict(x);
            }
        }
        println!("{}", line("5-fold on training set", score(&cv, &ys), ys.len()));

        let clf = Classifier::fit(&train_vecs.iter().collect::<Vec<_>>(), &ys);
        if let (Some(out), true) = (std::env::var_os("WRITE_WEIGHTS"), path == &models[0].0) {
            write_weights(&out, &clf, path, prefix, train.len());
        }
        for (name, set) in &tests {
            let texts: Vec<&str> = set.iter().map(|e| e.text.as_str()).collect();
            let (vecs, _) = embed_all(&backend, path, prefix, &texts);
            let preds: Vec<(usize, f32)> = vecs.iter().map(|v| clf.predict(v)).collect();
            let set_ys: Vec<usize> = set.iter().map(|e| e.route).collect();
            println!("{}", line(name, score(&preds, &set_ys), set.len()));
            println!("{}", breakdown(&preds, set));
            for ((p, c), e) in preds.iter().zip(set) {
                if *p != e.route && *c >= CONFIDENCE_FLOOR {
                    println!("      wrong & sure: {} -> {} ({:.2}) {}", ROUTES[e.route].label(), ROUTES[*p].label(), c, e.text.chars().take(70).collect::<String>());
                }
                // SHOW_UNSURE=1: also what it leaves to the next decider.
                if *c < CONFIDENCE_FLOOR && std::env::var("SHOW_UNSURE").is_ok_and(|v| v == "1") {
                    println!("      unsure:       {} ({} {:.2}) {}", ROUTES[e.route].label(), ROUTES[*p].label(), c, e.text.chars().take(70).collect::<String>());
                }
            }
        }
    }
}
