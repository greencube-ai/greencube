//! Which card does a message ask for: flashcards, a quiz, a document, a web
//! page, or none? The word lists the app has used
//! (`commands::card_kind_by_words_for_bench`) against a small classifier on the
//! router's embedding, scored on messages neither was written from:
//! scripts/routing/card-heldout.tsv, real messages (REAL=<file.tsv>, same
//! format, kept out of the repo), and 5-fold cross-validation over card.tsv.
//!
//! card_intent_eval <repo>/scripts <embeddinggemma.gguf>
//!
//! WRITE_WEIGHTS=<path.rs> writes the classifier, trained on all of card.tsv,
//! as the app's `card_intent_weights.rs`.

use app_lib::llm_text::ModelText;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use app_lib::llm_text::AddBos;
use llama_cpp_2::model::LlamaModel;
use std::time::Instant;

const PREFIX: &str = "task: classification | query: ";
const KINDS: [&str; 5] = ["FLASH", "QUIZ", "DOC", "PAGE", "NONE"];
/// No card: the safe side when nothing is sure enough.
const WEB: usize = 4;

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
    let train = read_tsv(&format!("{dir}/routing/card.tsv"));
    let heldout = read_tsv(&format!("{dir}/routing/card-heldout.tsv"));
    // The second held-out set (2026-10-27): what broke that day, and more.
    let heldout2 = read_tsv(&format!("{dir}/routing/card-heldout-2.tsv"));
    let real = std::env::var("REAL").map(|path| read_tsv(&path)).unwrap_or_default();
    println!("training {} | held-out {} + {} | real {} | confidence floor {floor}", train.len(), heldout.len(), heldout2.len(), real.len());

    let backend = LlamaBackend::init().expect("backend");
    let texts: Vec<&str> = train.iter().chain(&heldout).chain(&heldout2).chain(&real).map(|e| e.text.as_str()).collect();
    let (vectors, ms) = embed_all(&backend, model, &texts);
    let (tv, rest) = vectors.split_at(train.len());
    let (hv, rest) = rest.split_at(heldout.len());
    let (h2v, rv) = rest.split_at(heldout2.len());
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

    for (name, set, vs) in [("held-out", &heldout, hv), ("held-out 2", &heldout2, h2v), ("real messages", &real, rv)] {
        if set.is_empty() {
            continue;
        }
        println!("\n-- {name} ({} messages)", set.len());
        let words: Vec<usize> = set
            .iter()
            .map(|e| KINDS.iter().position(|k| *k == app_lib::commands::card_kind_by_words_for_bench(&e.text)).unwrap())
            .collect();
        println!("  word lists, mistakes:");
        let r = tally(&words, set, true);
        println!("  word lists  {r}/{} right", set.len());
        let embedded: Vec<usize> = vs.iter().map(|x| clf.kind(x, floor)).collect();
        println!("  embedding, mistakes:");
        let r = tally(&embedded, set, true);
        println!("  embedding   {r}/{} right", set.len());
        // The two ways to use both: one decides, the other fills its "none".
        let either = |first: &[usize], second: &[usize]| -> Vec<usize> {
            first.iter().zip(second).map(|(&a, &b)| if a == WEB { b } else { a }).collect()
        };
        let r = tally(&either(&embedded, &words), set, false);
        println!("  embedding, word lists when it says none   {r}/{} right", set.len());
        let r = tally(&either(&words, &embedded), set, false);
        println!("  word lists, embedding when they say none  {r}/{} right", set.len());
        // What the app decides today: the router's answer through the app's own
        // rules (why-questions, flashcards named and asked for, documents).
        let in_app: Vec<usize> = set
            .iter()
            .zip(&embedded)
            .map(|(e, &k)| KINDS.iter().position(|kind| *kind == app_lib::commands::card_kind_in_app_for_bench(&e.text, KINDS[k])).unwrap())
            .collect();
        println!("  the app's decision, mistakes:");
        let r = tally(&in_app, set, true);
        println!("  the app's decision  {r}/{} right", set.len());
    }

    if let Some(out) = std::env::var_os("WRITE_WEIGHTS") {
        let dim = tv[0].len();
        let mut s = String::from(
            "//! Produced by `examples/card_intent_eval.rs` (WRITE_WEIGHTS) from\n\
             //! scripts/routing/card.tsv: which card does a message ask for?\n\
             //! A softmax layer on the router's EmbeddingGemma vector.\n\n",
        );
        s.push_str(&format!("pub const CARD_DIM: usize = {dim};\n"));
        s.push_str(&format!("pub const CARD_FLOOR: f32 = {floor:?};\n"));
        s.push_str(&format!("pub const CARD_BIAS: [f32; {}] = {:?};\n", KINDS.len(), clf.b));
        s.push_str(&format!("pub static CARD_WEIGHTS: [[f32; {dim}]; {}] = [", KINDS.len()));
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
