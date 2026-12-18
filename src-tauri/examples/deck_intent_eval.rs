//! Does a message ask GreenCube to make a slide deck? The word list
//! (`asks_for_slides`) against a small classifier on the router's embedding,
//! scored on messages neither was written from: scripts/routing/deck-heldout.tsv,
//! 5-fold cross-validation over deck.tsv, and every prompt in scripts/bench as
//! a false-alarm check (none asks for a deck except slides.json, counted as
//! requests).
//!
//! deck_intent_eval <repo>/scripts <embeddinggemma.gguf>
//!
//! WRITE_WEIGHTS=<path.rs> writes the classifier, trained on all of deck.tsv,
//! as the app's `deck_intent_weights.rs`.

use app_lib::llm_text::ModelText;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use app_lib::llm_text::AddBos;
use llama_cpp_2::model::LlamaModel;
use std::time::Instant;

const PREFIX: &str = "task: classification | query: ";

struct Example {
    deck: bool,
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
            let _lang = parts.next()?;
            let text = parts.next()?.trim().to_string();
            Some(Example { deck: label == "DECK", text })
        })
        .collect()
}

/// Every prompt in the bench suites: the "prompt" fields and conversation turns.
fn bench_prompts(dir: &str) -> Vec<Example> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(format!("{dir}/bench")).unwrap() {
        let path = entry.unwrap().path();
        let deck = path.file_stem().is_some_and(|s| s == "slides");
        let value: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for item in value.as_array().into_iter().flatten() {
            for text in item["prompt"].as_str().into_iter().chain(
                item["turns"].as_array().into_iter().flatten().filter_map(|turn| turn.as_str()),
            ) {
                out.push(Example { deck, text: text.to_string() });
            }
        }
    }
    out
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

/// Logistic regression, full batch, the same way the router's softmax is fitted.
struct Classifier {
    w: Vec<f32>, // [dim], then the bias
}

impl Classifier {
    fn fit(xs: &[&Vec<f32>], ys: &[bool]) -> Self {
        let dim = xs[0].len();
        let mut w = vec![0.0f32; dim + 1];
        let (lr, decay, epochs) = (4.0f32, 1e-4f32, 400);
        for _ in 0..epochs {
            let mut grad = vec![0.0f32; dim + 1];
            for (x, &y) in xs.iter().zip(ys) {
                let g = Self::p(&w, x) - if y { 1.0 } else { 0.0 };
                for d in 0..dim {
                    grad[d] += g * x[d];
                }
                grad[dim] += g;
            }
            let n = xs.len() as f32;
            for d in 0..=dim {
                w[d] -= lr * (grad[d] / n + decay * w[d]);
            }
        }
        Classifier { w }
    }
    fn p(w: &[f32], x: &[f32]) -> f32 {
        let dim = x.len();
        let z = w[..dim].iter().zip(x).map(|(a, b)| a * b).sum::<f32>() + w[dim];
        1.0 / (1.0 + (-z).exp())
    }
}

/// Right, missed requests, false alarms.
fn tally(said: &[bool], set: &[Example], show: bool) -> (usize, usize, usize) {
    let (mut right, mut missed, mut false_alarm) = (0, 0, 0);
    for (s, e) in said.iter().zip(set) {
        if *s == e.deck {
            right += 1;
        } else if e.deck {
            missed += 1;
            if show {
                println!("    missed:      {}", e.text);
            }
        } else {
            false_alarm += 1;
            if show {
                println!("    false alarm: {}", e.text);
            }
        }
    }
    (right, missed, false_alarm)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = &args[0];
    let model = &args[1];
    let train = read_tsv(&format!("{dir}/routing/deck.tsv"));
    let heldout = read_tsv(&format!("{dir}/routing/deck-heldout.tsv"));
    let bench = bench_prompts(dir);
    println!("training {} | held-out {} | bench prompts {}", train.len(), heldout.len(), bench.len());

    // The app's own path: its router, its weights file, its call. A run of
    // its own: the engine library starts once a process, and here the app's
    // router starts it.
    if std::env::var("CHECK_APP").is_ok_and(|v| v == "1") {
        app_lib::embed_router::start_loading(true);
        let wait = Instant::now();
        while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let said: Vec<bool> =
            heldout.iter().map(|e| app_lib::embed_router::asks_for_deck(&e.text).expect("router loaded")).collect();
        let (r, m, f) = tally(&said, &heldout, true);
        println!("\n-- the app's router on held-out: {r}/{} right, {m} missed, {f} false alarms", heldout.len());
    }


    let backend = LlamaBackend::init().expect("backend");
    let texts: Vec<&str> = train.iter().chain(&heldout).chain(&bench).map(|e| e.text.as_str()).collect();
    let (vectors, ms) = embed_all(&backend, model, &texts);
    let (tv, rest) = vectors.split_at(train.len());
    let (hv, bv) = rest.split_at(heldout.len());
    println!("embedding: {ms:.1} ms a message");

    // 5-fold cross-validation over the training set.
    let mut cv_right = 0;
    for fold in 0..5 {
        let (fit_x, fit_y): (Vec<&Vec<f32>>, Vec<bool>) =
            tv.iter().zip(&train).enumerate().filter(|(i, _)| i % 5 != fold).map(|(_, (x, e))| (x, e.deck)).unzip();
        let clf = Classifier::fit(&fit_x, &fit_y);
        cv_right += tv
            .iter()
            .zip(&train)
            .enumerate()
            .filter(|(i, _)| i % 5 == fold)
            .filter(|(_, (x, e))| (Classifier::p(&clf.w, x) >= 0.5) == e.deck)
            .count();
    }
    println!("embedding, 5-fold on training: {cv_right}/{} right", train.len());

    let all_x: Vec<&Vec<f32>> = tv.iter().collect();
    let all_y: Vec<bool> = train.iter().map(|e| e.deck).collect();
    let clf = Classifier::fit(&all_x, &all_y);

    for (name, set, vecs) in [("held-out", &heldout, hv), ("bench prompts", &bench, bv)] {
        let show = name == "held-out";
        println!("\n-- {name} ({} messages, {} ask for a deck)", set.len(), set.iter().filter(|e| e.deck).count());
        let words: Vec<bool> = set.iter().map(|e| app_lib::commands::asks_for_slides_for_bench(&e.text)).collect();
        println!("  word list:");
        let (r, m, f) = tally(&words, set, show);
        println!("  word list  {r}/{} right, {m} requests missed, {f} false alarms", set.len());
        let embedded: Vec<bool> = vecs.iter().map(|x| Classifier::p(&clf.w, x) >= 0.5).collect();
        println!("  embedding:");
        let (r, m, f) = tally(&embedded, set, show);
        println!("  embedding  {r}/{} right, {m} requests missed, {f} false alarms", set.len());
    }

    if let Some(out) = std::env::var_os("WRITE_WEIGHTS") {
        let dim = tv[0].len();
        let mut s = String::from(
            "//! Produced by `examples/deck_intent_eval.rs` (WRITE_WEIGHTS) from\n\
             //! scripts/routing/deck.tsv: does a message ask for a slide deck?\n\
             //! A logistic layer on the router's EmbeddingGemma vector.\n\n",
        );
        s.push_str(&format!("pub const DECK_DIM: usize = {dim};\n"));
        s.push_str(&format!("pub const DECK_BIAS: f32 = {:?};\n", clf.w[dim]));
        s.push_str(&format!("pub static DECK_WEIGHTS: [f32; {dim}] = ["));
        for (i, v) in clf.w[..dim].iter().enumerate() {
            if i % 8 == 0 {
                s.push_str("\n    ");
            }
            s.push_str(&format!("{v:?}, "));
        }
        s.push_str("\n];\n");
        std::fs::write(&out, s).expect("write weights");
        println!("\nweights written to {}", out.to_string_lossy());
    }
}
