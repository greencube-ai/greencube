//! Does a message ask for a drawing that teaches, a picture, or neither? A
//! small three-way classifier on the router's EmbeddingGemma vector, trained
//! on scripts/routing/drawing.tsv, and what the app would show for each item
//! of a blind set, decided by code alone (no engine): the logic of 0.1.49,
//! the new rules, and the rules with the head.
//!
//! drawing_intent_eval <repo>/scripts <embeddinggemma.gguf> <heldout.json>
//!
//! WRITE_WEIGHTS=<path.rs> writes the head, trained on all of drawing.tsv,
//! as the app's `drawing_intent_weights.rs`.

use app_lib::llm_text::{AddBos, ModelText};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;

const PREFIX: &str = "task: classification | query: ";
const LABELS: [&str; 3] = ["DIAGRAM", "PICTURE", "NONE"];

fn read_tsv(path: &str) -> Vec<(usize, String)> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.splitn(3, '\t');
            let first = parts.next()?.trim().to_string();
            let label = LABELS.iter().position(|x| *x == first)?;
            let _lang = parts.next()?;
            Some((label, parts.next()?.trim().to_string()))
        })
        .collect()
}

fn embed_all(backend: &LlamaBackend, path: &str, texts: &[String]) -> Vec<Vec<f32>> {
    let model = LlamaModel::load_from_file(backend, path, &LlamaModelParams::default().with_n_gpu_layers(0)).expect("load embedding model");
    let params = LlamaContextParams::default().with_n_ctx(std::num::NonZeroU32::new(512)).with_n_batch(512).with_n_ubatch(512).with_embeddings(true);
    let mut ctx = model.new_context(backend, params).expect("context");
    texts
        .iter()
        .map(|text| {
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
            v.iter().map(|x| x / norm).collect()
        })
        .collect()
}

/// Softmax regression, full batch, as the router's own is fitted.
fn fit(xs: &[&Vec<f32>], ys: &[usize]) -> Vec<Vec<f32>> {
    let dim = xs[0].len();
    let mut w = vec![vec![0.0f32; dim + 1]; LABELS.len()];
    let (lr, decay, epochs) = (4.0f32, 1e-4f32, 500);
    for _ in 0..epochs {
        let mut grad = vec![vec![0.0f32; dim + 1]; LABELS.len()];
        for (x, &y) in xs.iter().zip(ys) {
            let p = probs(&w, x);
            for k in 0..LABELS.len() {
                let g = p[k] - if k == y { 1.0 } else { 0.0 };
                for d in 0..dim {
                    grad[k][d] += g * x[d];
                }
                grad[k][dim] += g;
            }
        }
        let n = xs.len() as f32;
        for k in 0..LABELS.len() {
            for d in 0..=dim {
                w[k][d] -= lr * (grad[k][d] / n + decay * w[k][d]);
            }
        }
    }
    w
}

fn probs(w: &[Vec<f32>], x: &[f32]) -> Vec<f32> {
    let dim = x.len();
    let z: Vec<f32> = w.iter().map(|wk| wk[..dim].iter().zip(x).map(|(a, b)| a * b).sum::<f32>() + wk[dim]).collect();
    let max = z.iter().cloned().fold(f32::MIN, f32::max);
    let e: Vec<f32> = z.iter().map(|v| (v - max).exp()).collect();
    let s: f32 = e.iter().sum();
    e.iter().map(|v| v / s).collect()
}

/// The head's answer: a label when it is sure enough, else nothing.
fn said(w: &[Vec<f32>], x: &[f32], floor: f32) -> Option<&'static str> {
    let p = probs(w, x);
    let (k, best) = p.iter().enumerate().fold((0, 0.0f32), |(bk, bv), (k, v)| if *v > bv { (k, *v) } else { (bk, bv) });
    (best >= floor).then_some(LABELS[k])
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, model, heldout_path) = (&args[0], &args[1], &args[2]);
    let train = read_tsv(&format!("{dir}/routing/drawing.tsv"));
    let heldout: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(heldout_path).unwrap()).unwrap();
    println!("training {} | held-out {}", train.len(), heldout.len());

    // WRITE_SUBJECTS=<path>: the drawable subjects' vectors, for shipping in the app.
    if let Some(out) = std::env::var_os("WRITE_SUBJECTS") {
        std::env::set_var("GREENCUBE_SUBJECTS_NOW", "1");
        app_lib::embed_router::start_loading(true);
        let wait = std::time::Instant::now();
        while !app_lib::embed_router::ready() && wait.elapsed().as_secs() < 120 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let bytes = app_lib::embed_router::subject_vectors_bytes().expect("subject vectors");
        std::fs::write(&out, &bytes).expect("write subject vectors");
        println!("subject vectors written: {} bytes to {}", bytes.len(), out.to_string_lossy());
        return;
    }

    // SUBJECTS=1: how close each school question is to the drawings by meaning, for
    // setting templates::SUBJECT_FLOOR (the app's own router and code, nothing else).
    if std::env::var("SUBJECTS").is_ok_and(|v| v == "1") {
        std::env::set_var("GREENCUBE_SUBJECTS_NOW", "1");
        app_lib::embed_router::start_loading(true);
        let wait = std::time::Instant::now();
        while !app_lib::embed_router::subjects_ready() && wait.elapsed().as_secs() < 180 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        for item in &heldout {
            let text = item["text"].as_str().unwrap_or("");
            if !app_lib::templates::learning_question(text) || !item["history"].as_array().is_none_or(|h| h.is_empty()) {
                continue;
            }
            if let Some((id, score, second)) = app_lib::embed_router::nearest_subject(text) {
                println!("SUBJ	{}	{}	{:.3}	{:.3}	{}	{}	{}", item["expect"].as_str().unwrap_or(""), item["group"].as_str().unwrap_or("-"), score, score - second, id, item["subject"].as_str().unwrap_or(""), text);
            }
        }
        return;
    }

    // The app's own router too, for the drawings matched by meaning (now, not after
    // the app's startup delay).
    std::env::set_var("GREENCUBE_SUBJECTS_NOW", "1");
    app_lib::embed_router::start_loading(true);
    let wait = std::time::Instant::now();
    while !app_lib::embed_router::subjects_ready() && wait.elapsed().as_secs() < 180 {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    // One engine library a process: the router's.
    let backend = app_lib::runtime::shared_backend().expect("backend");
    let mut texts: Vec<String> = train.iter().map(|(_, t)| t.clone()).collect();
    texts.extend(heldout.iter().map(|i| i["text"].as_str().unwrap_or("").to_string()));
    let started = std::time::Instant::now();
    let vectors = embed_all(backend, model, &texts);
    println!("embedding: {:.1} ms a message", started.elapsed().as_secs_f64() * 1000.0 / texts.len() as f64);
    let (tv, hv) = vectors.split_at(train.len());

    // 5-fold on the training set.
    let mut right = 0;
    for fold in 0..5 {
        let (fx, fy): (Vec<&Vec<f32>>, Vec<usize>) = tv.iter().zip(&train).enumerate().filter(|(i, _)| i % 5 != fold).map(|(_, (x, (y, _)))| (x, *y)).unzip();
        let w = fit(&fx, &fy);
        for (_, (x, (y, text))) in tv.iter().zip(&train).enumerate().filter(|(i, _)| i % 5 == fold) {
            let p = probs(&w, x);
            let k = p.iter().enumerate().fold((0, 0.0f32), |(bk, bv), (k, v)| if *v > bv { (k, *v) } else { (bk, bv) }).0;
            if k == *y {
                right += 1;
            } else {
                println!("  cv miss: {} said {} ({:.2}): {text}", LABELS[*y], LABELS[k], p[k]);
            }
        }
    }
    println!("5-fold on training: {right}/{} right", train.len());

    let all_x: Vec<&Vec<f32>> = tv.iter().collect();
    let all_y: Vec<usize> = train.iter().map(|(y, _)| *y).collect();
    let w = fit(&all_x, &all_y);

    // TEMPLATES=1: the school drawing each ask would get, by name (asked, or shown unasked).
    if std::env::var("TEMPLATES").is_ok_and(|v| v == "1") {
        std::env::set_var("GREENCUBE_SUBJECTS_NOW", "1");
        app_lib::embed_router::start_loading(true);
        let wait = std::time::Instant::now();
        while !app_lib::embed_router::subjects_ready() && wait.elapsed().as_secs() < 180 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        for item in &heldout {
            let text = item["text"].as_str().unwrap_or("");
            let asked = app_lib::templates::template_asked(text).unwrap_or("-");
            let shown = app_lib::templates::subject_to_show(text).unwrap_or("-");
            let meant = app_lib::templates::subject_by_meaning(text).unwrap_or("-");
            println!("TPL	{}	{}	{}	{asked}	{shown}	{meant}	{}	{text}", item["id"].as_str().unwrap_or(""), item["expect"].as_str().unwrap_or(""), item["group"].as_str().unwrap_or(""), item["subject"].as_str().unwrap_or(""));
        }
    }
    let floor: f32 = std::env::var("FLOOR").ok().and_then(|f| f.parse().ok()).unwrap_or(0.8);
    let show = std::env::var("SHOW").is_ok_and(|v| v == "1");
    for (name, old, use_head) in [("0.1.49 logic", true, false), ("new rules", false, false), ("new rules + head", false, true)] {
        let mut right = 0;
        let mut by_expect = std::collections::BTreeMap::<String, (usize, usize)>::new();
        let mut false_drawing = 0;
        for (item, x) in heldout.iter().zip(hv) {
            let text = item["text"].as_str().unwrap_or("");
            let history: Vec<(String, String)> = item["history"]
                .as_array()
                .map(|h| h.iter().map(|t| (t["role"].as_str().unwrap_or("").to_string(), t["text"].as_str().unwrap_or("").to_string())).collect())
                .unwrap_or_default();
            let head = if use_head { said(&w, x, floor) } else { None };
            let got = app_lib::commands::drawing_outcome_for_bench(text, &history, head, old);
            let expect = item["expect"].as_str().unwrap_or("");
            let entry = by_expect.entry(expect.to_string()).or_default();
            entry.1 += 1;
            if got == expect {
                right += 1;
                entry.0 += 1;
            } else {
                if got == "drawing" {
                    false_drawing += 1;
                }
                if show {
                    println!("  [{name}] {} expect {expect} got {got} ({}): {text}", item["id"].as_str().unwrap_or(""), item["lang"].as_str().unwrap_or(""));
                }
            }
        }
        println!(
            "\n{name}: {right}/{} right | drawing {}/{} | picture {}/{} | none {}/{} | drawn when not wanted: {false_drawing}",
            heldout.len(),
            by_expect.get("drawing").map_or(0, |e| e.0),
            by_expect.get("drawing").map_or(0, |e| e.1),
            by_expect.get("picture").map_or(0, |e| e.0),
            by_expect.get("picture").map_or(0, |e| e.1),
            by_expect.get("none").map_or(0, |e| e.0),
            by_expect.get("none").map_or(0, |e| e.1),
        );
    }

    if let Some(out) = std::env::var_os("WRITE_WEIGHTS") {
        let dim = tv[0].len();
        let mut s = String::from(
            "//! Produced by `examples/drawing_intent_eval.rs` (WRITE_WEIGHTS) from\n\
             //! scripts/routing/drawing.tsv: does a message ask for a drawing that\n\
             //! teaches, a picture, or neither? A softmax on the router's EmbeddingGemma vector.\n\n",
        );
        s.push_str(&format!("pub const DRAWING_DIM: usize = {dim};\n"));
        s.push_str("/// DIAGRAM, PICTURE, NONE.\n");
        s.push_str(&format!("pub const DRAWING_BIAS: [f32; 3] = [{:?}, {:?}, {:?}];\n", w[0][dim], w[1][dim], w[2][dim]));
        s.push_str(&format!("pub const DRAWING_FLOOR: f32 = {floor:?};\n"));
        s.push_str(&format!("pub static DRAWING_WEIGHTS: [[f32; {dim}]; 3] = ["));
        for wk in &w {
            s.push_str("\n    [");
            for (i, v) in wk[..dim].iter().enumerate() {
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
