//! Train the message router and write its weights as Rust source.
//!
//!     cargo run --example train_router --manifest-path src-tauri/Cargo.toml
//!
//! Reads `scripts/routing/dataset.tsv`, trains, scores itself against
//! `scripts/routing/testset.tsv` (real messages, never trained on), and writes
//! `src-tauri/src/routing_weights.rs`.
//!
//! It uses `app_lib::routing::features` — the same function the app uses at
//! runtime — on purpose. A classifier that builds features one way in training
//! and another way in production is the classic way to ship something that
//! scored beautifully and does not work, and it fails silently rather than
//! loudly. There is one extractor and both sides call it.
//!
//! The model is multinomial logistic regression trained by plain gradient
//! descent. It is deliberately the simplest thing that can work: 141 examples
//! cannot support anything clever, and something we can retrain in a second
//! when twenty real messages arrive is worth more than something better we
//! would be reluctant to touch.

use app_lib::routing::{features, softmax, Route, BUCKETS, CONFIDENCE_FLOOR};
use std::collections::HashMap;
use std::fmt::Write as _;

const EPOCHS: usize = 60;
const LEARNING_RATE: f32 = 0.5;
/// Pulls weights toward zero each step. With this few examples the model will
/// happily memorise the corpus, and a memorised model is confidently wrong on
/// the first sentence nobody thought to write down.
const WEIGHT_DECAY: f32 = 1e-2;

struct Example {
    route: Route,
    lang: String,
    text: String,
}

fn read_tsv(path: &str) -> Vec<Example> {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("could not read {path}: {e}"));
    raw.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let route = Route::from_label(parts.next()?)?;
            let lang = parts.next()?.to_string();
            let text = parts.next()?.to_string();
            Some(Example { route, lang, text })
        })
        .collect()
}

/// Train on a subset and return (weights, bias).
fn train_on(examples: &[&Example]) -> (Vec<Vec<f32>>, Vec<f32>) {
    let n_routes = Route::ALL.len();
    let mut weights: Vec<Vec<f32>> = vec![vec![0.0; BUCKETS]; n_routes];
    let mut bias: Vec<f32> = vec![0.0; n_routes];
    let prepared: Vec<(Vec<usize>, usize)> = examples
        .iter()
        .map(|e| (features(&e.text), e.route as usize))
        .collect();

    for _ in 0..EPOCHS {
        for (feats, target) in &prepared {
            if feats.is_empty() {
                continue;
            }
            let scale = 1.0 / (feats.len() as f32).sqrt();
            let mut raw = [0.0f32; Route::ALL.len()];
            for (r, row) in weights.iter().enumerate() {
                let mut sum = bias[r];
                for &f in feats {
                    sum += row[f];
                }
                raw[r] = sum * scale;
            }
            let probs = softmax(raw);
            for r in 0..n_routes {
                let want = if r == *target { 1.0 } else { 0.0 };
                let error = probs[r] - want;
                let step = LEARNING_RATE * error * scale;
                for &f in feats {
                    weights[r][f] -= step + LEARNING_RATE * WEIGHT_DECAY * weights[r][f];
                }
                bias[r] -= LEARNING_RATE * error;
            }
        }
    }
    (weights, bias)
}

/// Score one message against a trained model.
fn predict(weights: &[Vec<f32>], bias: &[f32], text: &str) -> (usize, f32) {
    let feats = features(text);
    let scale = if feats.is_empty() { 1.0 } else { 1.0 / (feats.len() as f32).sqrt() };
    let mut raw = [0.0f32; Route::ALL.len()];
    for (r, row) in weights.iter().enumerate() {
        let mut sum = bias[r];
        for &f in &feats {
            sum += row[f];
        }
        raw[r] = sum * scale;
    }
    let probs = softmax(raw);
    let best = (0..probs.len()).max_by(|a, b| probs[*a].total_cmp(&probs[*b])).unwrap();
    (best, probs[best])
}

/// The only number that means anything with a corpus this small.
///
/// Training accuracy on 139 examples against 12,288 weights is a memory test,
/// and it will read 100% while the router is useless on the first sentence
/// nobody thought to write down. This holds a fifth of the corpus back, trains
/// on the rest, and asks about the part it has never seen — five times over,
/// so every example gets a turn at being unseen.
fn cross_validate(all: &[Example]) {
    const FOLDS: usize = 5;
    let (mut right, mut unsure, mut wrong) = (0usize, 0usize, 0usize);
    let mut misses = Vec::new();
    let mut all_predictions: Vec<(f32, bool)> = Vec::new();

    for fold in 0..FOLDS {
        let train: Vec<&Example> = all
            .iter()
            .enumerate()
            .filter(|(i, _)| i % FOLDS != fold)
            .map(|(_, e)| e)
            .collect();
        let held: Vec<&Example> = all
            .iter()
            .enumerate()
            .filter(|(i, _)| i % FOLDS == fold)
            .map(|(_, e)| e)
            .collect();
        let (w, b) = train_on(&train);
        for e in held {
            let (best, conf) = predict(&w, &b, &e.text);
            all_predictions.push((conf, Route::ALL[best] == e.route));
            if conf < CONFIDENCE_FLOOR {
                unsure += 1;
            } else if Route::ALL[best] == e.route {
                right += 1;
            } else {
                wrong += 1;
                misses.push(format!(
                    "    wanted {:7} got {:7} ({:.0}%)  \"{}\"",
                    e.route.label(),
                    Route::ALL[best].label(),
                    conf * 100.0,
                    e.text
                ));
            }
        }
    }

    let total = right + unsure + wrong;
    println!("=== held-out (5-fold), floor {CONFIDENCE_FLOOR} ===");
    println!("  decided and right : {right}/{total}");
    println!("  unsure -> engine  : {unsure}/{total}");
    println!("  decided and WRONG : {wrong}/{total}");
    for m in misses.iter().take(12) {
        println!("{m}");
    }
    if misses.len() > 12 {
        println!("    ... and {} more", misses.len() - 12);
    }

    // The router does not have to be right about everything. It has to know
    // when it does not know — anything it declines falls through to the engine
    // under a grammar, which is slower and better informed. So the question is
    // not "how accurate is it" but "how high must the bar be before the
    // mistakes stop", and what fraction it still decides at that bar.
    println!("
  floor   decided   of those wrong   sent to engine");
    for floor in [0.55f32, 0.70, 0.80, 0.90, 0.95, 0.98] {
        let (mut d_right, mut d_wrong, mut sent) = (0usize, 0usize, 0usize);
        for (conf, correct) in &all_predictions {
            if *conf < floor {
                sent += 1;
            } else if *correct {
                d_right += 1;
            } else {
                d_wrong += 1;
            }
        }
        let decided = d_right + d_wrong;
        let pct = |n: usize, d: usize| if d == 0 { 0.0 } else { n as f32 * 100.0 / d as f32 };
        println!(
            "  {floor:.2}   {decided:3} ({:4.0}%)   {d_wrong:3} ({:4.0}%)        {sent:3} ({:4.0}%)",
            pct(decided, total),
            pct(d_wrong, decided),
            pct(sent, total),
        );
    }
    println!();
}

fn main() {
    let train = read_tsv("../scripts/routing/dataset.tsv");
    let test = read_tsv("../scripts/routing/testset.tsv");
    assert!(!train.is_empty(), "no training examples found");

    cross_validate(&train);

    let n_routes = Route::ALL.len();
    let mut weights: Vec<Vec<f32>> = vec![vec![0.0; BUCKETS]; n_routes];
    let mut bias: Vec<f32> = vec![0.0; n_routes];

    // Features are the same for every epoch, so pay for them once.
    let prepared: Vec<(Vec<usize>, usize)> = train
        .iter()
        .map(|e| (features(&e.text), e.route as usize))
        .collect();

    for _ in 0..EPOCHS {
        for (feats, target) in &prepared {
            if feats.is_empty() {
                continue;
            }
            let scale = 1.0 / (feats.len() as f32).sqrt();
            let mut raw = [0.0f32; Route::ALL.len()];
            for (r, row) in weights.iter().enumerate() {
                let mut sum = bias[r];
                for &f in feats {
                    sum += row[f];
                }
                raw[r] = sum * scale;
            }
            let probs = softmax(raw);
            for r in 0..n_routes {
                let want = if r == *target { 1.0 } else { 0.0 };
                let error = probs[r] - want;
                let step = LEARNING_RATE * error * scale;
                for &f in feats {
                    weights[r][f] -= step + LEARNING_RATE * WEIGHT_DECAY * weights[r][f];
                }
                bias[r] -= LEARNING_RATE * error;
            }
        }
    }

    // --- How well did it do, honestly ---
    let mut right = 0usize;
    let mut unsure = 0usize;
    let mut by_lang: HashMap<String, (usize, usize)> = HashMap::new();
    let mut wrong_examples = Vec::new();

    for e in &train {
        let feats = features(&e.text);
        let scale = if feats.is_empty() { 1.0 } else { 1.0 / (feats.len() as f32).sqrt() };
        let mut raw = [0.0f32; Route::ALL.len()];
        for (r, row) in weights.iter().enumerate() {
            let mut sum = bias[r];
            for &f in &feats {
                sum += row[f];
            }
            raw[r] = sum * scale;
        }
        let probs = softmax(raw);
        let best = (0..n_routes).max_by(|a, b| probs[*a].total_cmp(&probs[*b])).unwrap();
        let confident = probs[best] >= CONFIDENCE_FLOOR;
        let correct = Route::ALL[best] == e.route;
        if !confident {
            unsure += 1;
        } else if correct {
            right += 1;
        } else {
            wrong_examples.push(format!(
                "    {} -> {} ({:.0}%)  \"{}\"",
                e.route.label(),
                Route::ALL[best].label(),
                probs[best] * 100.0,
                e.text
            ));
        }
        let slot = by_lang.entry(e.lang.clone()).or_insert((0, 0));
        slot.1 += 1;
        if confident && correct {
            slot.0 += 1;
        }
    }

    println!("training examples : {}", train.len());
    println!("confident + right : {right}");
    println!("unsure (-> engine): {unsure}");
    println!("confident + WRONG : {}", wrong_examples.len());
    for w in &wrong_examples {
        println!("{w}");
    }
    let mut langs: Vec<_> = by_lang.into_iter().collect();
    langs.sort();
    for (lang, (ok, total)) in langs {
        println!("  {lang}: {ok}/{total}");
    }

    if !test.is_empty() {
        println!("\n--- real messages (never trained on) ---");
        for e in &test {
            let feats = features(&e.text);
            let scale = if feats.is_empty() { 1.0 } else { 1.0 / (feats.len() as f32).sqrt() };
            let mut raw = [0.0f32; Route::ALL.len()];
            for (r, row) in weights.iter().enumerate() {
                let mut sum = bias[r];
                for &f in &feats {
                    sum += row[f];
                }
                raw[r] = sum * scale;
            }
            let probs = softmax(raw);
            let best = (0..n_routes).max_by(|a, b| probs[*a].total_cmp(&probs[*b])).unwrap();
            let verdict = if probs[best] < CONFIDENCE_FLOOR {
                "unsure -> asks the engine".to_string()
            } else if Route::ALL[best] == e.route {
                format!("right ({:.0}%)", probs[best] * 100.0)
            } else {
                format!("WRONG, said {} ({:.0}%)", Route::ALL[best].label(), probs[best] * 100.0)
            };
            println!("  want {:7} {verdict:32} \"{}\"", e.route.label(), e.text);
        }
    }

    // --- Write the weights ---
    let mut out = String::new();
    out.push_str(
        "//! Trained router weights. GENERATED — do not edit by hand.\n\
         //!\n\
         //! Produced by `cargo run --example train_router` from\n\
         //! `scripts/routing/dataset.tsv`. To change the router, add examples\n\
         //! there and re-run it; editing numbers here achieves nothing except\n\
         //! making them disagree with the corpus that explains them.\n\
         //!\n\
         //! These are meaningless if `routing::features` or `routing::BUCKETS`\n\
         //! changes, because every pattern would land in a different slot. Both\n\
         //! live next door for that reason.\n\n",
    );
    let _ = writeln!(out, "use crate::routing::BUCKETS;\n");
    let _ = writeln!(
        out,
        "pub static BIAS: [f32; {}] = [{}];\n",
        n_routes,
        bias.iter().map(|b| format!("{b:.6}")).collect::<Vec<_>>().join(", ")
    );
    let _ = writeln!(out, "pub static WEIGHTS: [[f32; BUCKETS]; {n_routes}] = [");
    for row in &weights {
        out.push_str("    [\n");
        for chunk in row.chunks(8) {
            out.push_str("        ");
            for v in chunk {
                let _ = write!(out, "{v:.5}, ");
            }
            out.push('\n');
        }
        out.push_str("    ],\n");
    }
    out.push_str("];\n");

    let path = "src/routing_weights.rs";
    std::fs::write(path, out).unwrap_or_else(|e| panic!("could not write {path}: {e}"));
    println!("\nwrote {path}");
}
