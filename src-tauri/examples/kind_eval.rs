//! Which source should answer a web question: sports data, market data,
//! weather, news, who holds an office now, or the web? The word lists the app
//! has used (`commands::web_kind_by_words_for_bench`) against a small
//! classifier on the router's embedding, scored on messages neither was written
//! from: scripts/routing/kind-heldout.tsv (real messages from a friend's session
//! and every question of scripts/bench/online-topics*.json), and 5-fold
//! cross-validation over kind.tsv.
//!
//! kind_eval <repo>/scripts <embeddinggemma.gguf>
//!
//! WRITE_WEIGHTS=<path.rs> writes the classifier, trained on all of kind.tsv,
//! as the app's `kind_weights.rs`.

use app_lib::llm_text::ModelText;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use app_lib::llm_text::AddBos;
use llama_cpp_2::model::LlamaModel;
use std::time::Instant;

const PREFIX: &str = "task: classification | query: ";
const KINDS: [&str; 6] = ["SPORTS", "MARKET", "WEATHER", "NEWS", "OFFICE", "WEB"];
const WEB: usize = 5;

struct Example {
    kind: usize,
    text: String,
}

fn read_tsv(path: &str) -> Vec<Example> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("could not read {path}: {e}"))
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.splitn(3, '\t');
            let label = parts.next().unwrap_or("").trim();
            let _lang = parts.next();
            let text = parts.next().unwrap_or("").trim().to_string();
            let kind = KINDS.iter().position(|k| *k == label).unwrap_or_else(|| panic!("unknown kind in {path}: {l}"));
            Example { kind, text }
        })
        .collect()
}

fn embed_all(backend: &LlamaBackend, path: &str, texts: &[&str]) -> (Vec<Vec<f32>>, f64) {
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
        let tokens = model.str_to_token(&format!("{PREFIX}{text}"), AddBos::Always).expect("tokenize");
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
    (out, started.elapsed().as_secs_f64() * 1000.0 / texts.len().max(1) as f64)
}

/// Softmax regression, full batch: one weight row and a bias per kind.
struct Classifier {
    w: Vec<Vec<f32>>,
    b: Vec<f32>,
}

impl Classifier {
    fn fit(xs: &[&Vec<f32>], ys: &[usize]) -> Self {
        let dim = xs[0].len();
        let k = KINDS.len();
        let mut w = vec![vec![0.0f32; dim]; k];
        let mut b = vec![0.0f32; k];
        let (lr, decay, epochs) = (4.0f32, 1e-4f32, 400);
        for _ in 0..epochs {
            let mut gw = vec![vec![0.0f32; dim]; k];
            let mut gb = vec![0.0f32; k];
            for (x, &y) in xs.iter().zip(ys) {
                let p = Self::probs(&w, &b, x);
                for c in 0..k {
                    let g = p[c] - if c == y { 1.0 } else { 0.0 };
                    for d in 0..dim {
                        gw[c][d] += g * x[d];
                    }
                    gb[c] += g;
                }
            }
            let n = xs.len() as f32;
            for c in 0..k {
                for d in 0..dim {
                    w[c][d] -= lr * (gw[c][d] / n + decay * w[c][d]);
                }
                b[c] -= lr * gb[c] / n;
            }
        }
        Classifier { w, b }
    }
    fn probs(w: &[Vec<f32>], b: &[f32], x: &[f32]) -> Vec<f32> {
        let z: Vec<f32> = w.iter().zip(b).map(|(row, bias)| row.iter().zip(x).map(|(a, v)| a * v).sum::<f32>() + bias).collect();
        let max = z.iter().cloned().fold(f32::MIN, f32::max);
        let e: Vec<f32> = z.iter().map(|v| (v - max).exp()).collect();
        let s: f32 = e.iter().sum();
        e.iter().map(|v| v / s).collect()
    }
    /// The kind, or WEB when no kind is sure enough: the web answers anything.
    fn kind(&self, x: &[f32], floor: f32) -> usize {
        let p = Self::probs(&self.w, &self.b, x);
        let (best, top) = p.iter().enumerate().fold((WEB, 0.0f32), |acc, (i, &v)| if v > acc.1 { (i, v) } else { acc });
        if top >= floor { best } else { WEB }
    }
}

/// Right out of the set, per kind, and every mistake when asked.
fn tally(said: &[usize], set: &[Example], show: bool) -> usize {
    let mut right = 0;
    let mut per = vec![(0usize, 0usize); KINDS.len()];
    for (s, e) in said.iter().zip(set) {
        per[e.kind].1 += 1;
        if *s == e.kind {
            right += 1;
            per[e.kind].0 += 1;
        } else if show {
            println!("    {:<7} said {:<7} {}", KINDS[e.kind], KINDS[*s], e.text);
        }
    }
    let line: Vec<String> = KINDS.iter().zip(&per).filter(|(_, p)| p.1 > 0).map(|(k, p)| format!("{k} {}/{}", p.0, p.1)).collect();
    println!("    {}", line.join("  "));
    right
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = &args[0];
    let model = &args[1];
    let floor: f32 = std::env::var("FLOOR").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
    let train = read_tsv(&format!("{dir}/routing/kind.tsv"));
    let heldout = read_tsv(&format!("{dir}/routing/kind-heldout.tsv"));
    println!("training {} | held-out {} | confidence floor {floor}", train.len(), heldout.len());

    // The app's own path: its router, its weights file, its call. A run of its
    // own: the engine library starts once a process, and here the app's router
    // starts it.
    if std::env::var("CHECK_APP").is_ok_and(|v| v == "1") {
        app_lib::embed_router::start_loading(true);
        let wait = Instant::now();
        while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let said: Vec<usize> = heldout
            .iter()
            .map(|e| {
                let kind = app_lib::embed_router::web_kind(&e.text).expect("router loaded");
                let label = format!("{kind:?}").to_uppercase();
                KINDS.iter().position(|k| *k == label).expect("a known kind")
            })
            .collect();
        println!("\n-- the app's router on held-out, mistakes:");
        let r = tally(&said, &heldout, true);
        println!("  the app's router  {r}/{} right", heldout.len());
        return;
    }

    let backend = LlamaBackend::init().expect("backend");
    let texts: Vec<&str> = train.iter().chain(&heldout).map(|e| e.text.as_str()).collect();
    let (vectors, ms) = embed_all(&backend, model, &texts);
    let (tv, hv) = vectors.split_at(train.len());
    println!("embedding: {ms:.1} ms a message");

    // 5-fold cross-validation over the training set.
    let mut cv_right = 0;
    for fold in 0..5 {
        let (fit_x, fit_y): (Vec<&Vec<f32>>, Vec<usize>) =
            tv.iter().zip(&train).enumerate().filter(|(i, _)| i % 5 != fold).map(|(_, (x, e))| (x, e.kind)).unzip();
        let clf = Classifier::fit(&fit_x, &fit_y);
        cv_right += tv.iter().zip(&train).enumerate().filter(|(i, _)| i % 5 == fold).filter(|(_, (x, e))| clf.kind(x, floor) == e.kind).count();
    }
    println!("embedding, 5-fold on training: {cv_right}/{} right", train.len());

    let all_x: Vec<&Vec<f32>> = tv.iter().collect();
    let all_y: Vec<usize> = train.iter().map(|e| e.kind).collect();
    let clf = Classifier::fit(&all_x, &all_y);

    println!("\n-- held-out ({} messages)", heldout.len());
    let words: Vec<usize> = heldout
        .iter()
        .map(|e| KINDS.iter().position(|k| *k == app_lib::commands::web_kind_by_words_for_bench(&e.text)).unwrap())
        .collect();
    println!("  word lists, mistakes:");
    let r = tally(&words, &heldout, true);
    println!("  word lists  {r}/{} right", heldout.len());
    let embedded: Vec<usize> = hv.iter().map(|x| clf.kind(x, floor)).collect();
    println!("  embedding, mistakes:");
    let r = tally(&embedded, &heldout, true);
    println!("  embedding   {r}/{} right", heldout.len());

    if let Some(out) = std::env::var_os("WRITE_WEIGHTS") {
        let dim = tv[0].len();
        let mut s = String::from(
            "//! Produced by `examples/kind_eval.rs` (WRITE_WEIGHTS) from\n\
             //! scripts/routing/kind.tsv: which source should answer a web question?\n\
             //! A softmax layer on the router's EmbeddingGemma vector.\n\n",
        );
        s.push_str(&format!("pub const KIND_DIM: usize = {dim};\n"));
        s.push_str(&format!("pub const KIND_FLOOR: f32 = {floor:?};\n"));
        s.push_str(&format!("pub const KIND_BIAS: [f32; {}] = {:?};\n", KINDS.len(), clf.b));
        s.push_str(&format!("pub static KIND_WEIGHTS: [[f32; {dim}]; {}] = [", KINDS.len()));
        for row in &clf.w {
            s.push_str("\n    [");
            for (i, v) in row.iter().enumerate() {
                if i % 8 == 0 {
                    s.push_str("\n        ");
                }
                s.push_str(&format!("{v:?}, "));
            }
            s.push_str("\n    ],");
        }
        s.push_str("\n];\n");
        std::fs::write(&out, s).expect("write weights");
        println!("\nweights written to {}", out.to_string_lossy());
    }
}
