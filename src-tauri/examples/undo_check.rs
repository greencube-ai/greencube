//! Test only: are the next-word scores the same after wrong guesses were taken back?
//! undo_check <model.gguf> <text file> [words]
use app_lib::{llm_text::{AddBos, ModelText}, runtime};
use llama_cpp_2::context::{params::LlamaContextParams, session::LlamaStateSeqFlags, LlamaContext};
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::token::LlamaToken;
use std::num::NonZeroU32;

const START: usize = 64;
const ROOM: u32 = 6;

fn decode(ctx: &mut LlamaContext, words: &[LlamaToken], from: usize) {
    let mut batch = LlamaBatch::new(words.len().max(1), 1);
    for (i, word) in words.iter().enumerate() {
        batch.add(*word, (from + i) as i32, &[0], true).expect("batch");
    }
    ctx.decode(&mut batch).expect("decode");
}

/// (KL divergence, biggest difference in log-probability among the ten likeliest, same first choice, lead of the first choice)
fn compare(a: &[f32], b: &[f32]) -> (f64, f64, bool, f64) {
    let soft = |x: &[f32]| {
        let top = x.iter().cloned().fold(f32::MIN, f32::max) as f64;
        let sum: f64 = x.iter().map(|v| (*v as f64 - top).exp()).sum();
        x.iter().map(|v| *v as f64 - top - sum.ln()).collect::<Vec<f64>>()
    };
    let (p, q) = (soft(a), soft(b));
    let kl = p.iter().zip(&q).map(|(p, q)| p.exp() * (p - q)).sum();
    let mut order: Vec<usize> = (0..p.len()).collect();
    order.sort_by(|x, y| p[*y].total_cmp(&p[*x]));
    let worst = order[..10].iter().map(|&i| (p[i] - q[i]).abs()).fold(0.0, f64::max);
    let best = (0..q.len()).max_by(|x, y| q[*x].total_cmp(&q[*y])).unwrap();
    (kl, worst, best == order[0], p[order[0]] - p[order[1]])
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let loaded = runtime::load_model_cpu_only(&args[1]).expect("load");
    let model = &loaded.model;
    let text = std::fs::read_to_string(&args[2]).expect("text");
    let count: usize = args.get(3).and_then(|n| n.parse().ok()).unwrap_or(400);
    let words: Vec<LlamaToken> = model.str_to_token(&text, AddBos::Always).expect("words").into_iter().take(count).collect();
    let n = words.len();
    println!("{} | {} | {n} words", args[1], loaded.acceleration.label());
    let open = |room: u32| {
        let params = LlamaContextParams::default().with_n_ctx(NonZeroU32::new(2048)).with_n_batch(512).with_n_ubatch(512).with_n_rs_seq(room);
        let mut ctx = model.new_context(loaded.backend, params).expect("context");
        decode(&mut ctx, &words[..START], 0);
        ctx
    };
    let wrong = |i: usize, j: usize| words[(i * 31 + j * 17 + 7) % n];
    let mut runs: Vec<(&str, Vec<Option<Vec<f32>>>)> = Vec::new();

    // What 0.1.56 does: one word at a time, no room to step back.
    let mut plain = vec![None; n];
    let mut ctx = open(0);
    for i in START..n {
        decode(&mut ctx, &words[i..=i], i);
        plain[i] = Some(ctx.get_logits_ith(0).to_vec());
    }
    drop(ctx);

    let mut scores = vec![None; n];
    let mut ctx = open(ROOM);
    for i in START..n {
        decode(&mut ctx, &words[i..=i], i);
        scores[i] = Some(ctx.get_logits_ith(0).to_vec());
    }
    drop(ctx);
    runs.push(("one at a time, with room to step back", scores));

    // Right words only, 2 to 7 at once: how much the batch size alone changes.
    let mut scores = vec![None; n];
    let mut ctx = open(ROOM);
    let (mut i, mut turn) = (START, 0);
    while i < n {
        let size = (turn % 6 + 2).min(n - i);
        decode(&mut ctx, &words[i..i + size], i);
        for j in 0..size { scores[i + j] = Some(ctx.get_logits_ith(j as i32).to_vec()); }
        i += size;
        turn += 1;
    }
    drop(ctx);
    runs.push(("2 to 7 right words at once", scores));

    // Each step: the right word, `good` right guesses, then wrong ones that are taken back.
    for (name, most_good, save) in [
        ("all guesses wrong, taken back", 0usize, 0u8),
        ("some guesses right, the rest taken back", 3, 0),
        ("the same, the whole state saved and loaded each time", 3, 1),
        ("the same, the running state saved, spoilt and loaded", 3, 2),
    ] {
        let mut scores = vec![None; n];
        let mut ctx = open(ROOM);
        let (mut i, mut turn) = (START, 0);
        while i < n {
            let guesses = turn % 6 + 1;
            let good = (turn % (most_good + 1)).min(guesses - 1).min(n - i - 1);
            let mut batch: Vec<LlamaToken> = words[i..=i + good].to_vec();
            batch.extend((good..guesses).map(|j| wrong(i, j)));
            decode(&mut ctx, &batch, i);
            for j in 0..=good { scores[i + j] = Some(ctx.get_logits_ith(j as i32).to_vec()); }
            i += good + 1;
            turn += 1;
            assert!(matches!(ctx.clear_kv_cache_seq(Some(0), Some(i as u32), None), Ok(true)), "not taken back");
            if save == 1 {
                let state = ctx.state_seq_get(0, LlamaStateSeqFlags::empty()).expect("save");
                ctx.clear_kv_cache();
                ctx.state_seq_set(&state, 0).expect("load");
            }
            if save == 2 {
                let state = ctx.state_seq_get(0, LlamaStateSeqFlags::PARTIAL_ONLY).expect("save");
                decode(&mut ctx, &[wrong(i, 1)], i);
                decode(&mut ctx, &[wrong(i, 2)], i + 1);
                ctx.state_seq_set(&state, 0).expect("load");
                let _ = ctx.clear_kv_cache_seq(Some(0), Some(i as u32), None);
            }
        }
        runs.push((name, scores));
    }

    for (name, scores) in &runs {
        let mut kl = Vec::new();
        let (mut worst, mut other, mut close) = (0.0f64, 0, Vec::new());
        for i in START..n {
            let (Some(a), Some(b)) = (&plain[i], &scores[i]) else { continue };
            let (k, w, same, lead) = compare(a, b);
            kl.push(k);
            worst = worst.max(w);
            if !same { other += 1; close.push(lead); }
        }
        let half = kl.len() / 2;
        let mean = |x: &[f64]| x.iter().sum::<f64>() / x.len().max(1) as f64;
        let (first, second) = (mean(&kl[..half]), mean(&kl[half..]));
        let mut sorted = kl.clone();
        sorted.sort_by(f64::total_cmp);
        println!("{name:52} | KL mean {:.6} (first half {first:.6}, second {second:.6}) p95 {:.6} max {:.4} | top-10 off by at most {worst:.3} | other first choice {other} of {} (its lead there {:.2?})",
            mean(&kl), sorted[sorted.len() * 95 / 100], sorted[sorted.len() - 1], kl.len(), &close[..close.len().min(8)]);
    }
}
