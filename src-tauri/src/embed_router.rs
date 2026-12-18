//! The router for Sprout and up: a small embedding model reads what a message
//! MEANS, and a softmax trained on `scripts/routing/dataset.tsv` decides where
//! it goes. Seed keeps the character-pattern router, which costs no memory.
//!
//! Why: the character router decides only about a third of messages; the rest
//! go to the engine under a grammar (0.4-3 s each, wrong about 1 in 20). Over
//! 127 held-out messages EmbeddingGemma 300M decided 91% at 99% right, in
//! ~26 ms, for ~200 MB of memory (docs/MEASUREMENTS.md, 2026-10-01).
//!
//! It loads on its own thread at startup, on the processor, and is never in the
//! way: until it is ready, or if it cannot load, `classify` answers None and
//! the character router answers as before.

use crate::llm_text::ModelText;
use crate::embed_router_weights::{BIAS, DIM, MODEL_FILE, PREFIX, WEIGHTS};
use crate::routing::{Route, CONFIDENCE_FLOOR};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use crate::llm_text::AddBos;
use llama_cpp_2::model::LlamaModel;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// The context, behind the one lock every use goes through.
struct Embedder(LlamaContext<'static>, &'static LlamaModel);

// SAFETY: a llama.cpp context may be used from any thread, one at a time; the
// Mutex around it is that "one at a time". It is never touched outside it.
unsafe impl Send for Embedder {}

static EMBEDDER: OnceLock<Mutex<Embedder>> = OnceLock::new();

/// The last few answers: one message is routed from several places.
static RECENT: Mutex<VecDeque<(String, Option<(Route, f32)>)>> = Mutex::new(VecDeque::new());

pub fn model_path() -> std::path::PathBuf {
    crate::models::models_dir().join(MODEL_FILE)
}

/// Whether a load has been started: once is enough, however often it is asked
/// for (startup, a download finishing, Seed finding room beside its engine).
static LOAD_STARTED: AtomicBool = AtomicBool::new(false);

/// Load the embedding model in the background, when this machine should have
/// it and the file is there.
pub fn start_loading(wanted: bool) {
    if !wanted {
        log::info!("Router: character patterns for now (Seed loads the embedding router only if there is room beside its engine)");
        return;
    }
    let path = model_path();
    if !path.exists() {
        log::info!("Router: character patterns ({MODEL_FILE} not downloaded)");
        return;
    }
    if LOAD_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("greencube-embed-router".into())
        .spawn(move || {
            let started = std::time::Instant::now();
            match load(&path) {
                Ok((ctx, model)) => {
                    let _ = EMBEDDER.set(Mutex::new(Embedder(ctx, model)));
                    log::info!("Router: {MODEL_FILE} ready in {} ms", started.elapsed().as_millis());
                    // The shipped vectors cost nothing; only a stale list is computed here,
                    // and not at startup, when the first message wants the processor.
                    if shipped_subjects().is_some() {
                        prepare_subjects();
                    } else {
                        let delay = std::env::var("GREENCUBE_SUBJECTS_NOW").map_or(90, |_| 0);
                        std::thread::sleep(std::time::Duration::from_secs(delay));
                        prepare_subjects();
                    }
                }
                Err(error) => log::warn!("Router: {MODEL_FILE} did not load ({error}); character patterns instead"),
            }
        })
        .ok();
}

fn load(path: &std::path::Path) -> anyhow::Result<(LlamaContext<'static>, &'static LlamaModel)> {
    let backend = crate::runtime::shared_backend()?;
    // Lives as long as the app: the context borrows it.
    let model: &'static LlamaModel = Box::leak(Box::new(LlamaModel::load_from_file(
        backend,
        path,
        &LlamaModelParams::default().with_n_gpu_layers(0),
    )?));
    // Small on purpose: routing runs before every message, and the app froze twice
    // with a 2,048-token context here (robot, 14 Nov). Passages get their own context
    // for as long as they are read (see `passages_within`).
    let params = LlamaContextParams::default()
        .with_n_ctx(std::num::NonZeroU32::new(512))
        .with_n_batch(512)
        .with_n_ubatch(512)
        .with_n_threads(2)
        .with_n_threads_batch(2)
        .with_embeddings(true);
    Ok((model.new_context(backend, params)?, model))
}

/// Whether the embedding router has loaded (for measurements and the log).
pub fn ready() -> bool {
    EMBEDDER.get().is_some()
}

/// `None` while there is no embedding router (not wanted, not ready, failed);
/// otherwise its answer, which is itself `None` below the confidence floor.
pub fn classify(text: &str) -> Option<Option<(Route, f32)>> {
    let embedder = EMBEDDER.get()?;
    if crate::routing::normalize(text).is_empty() {
        return Some(None);
    }
    if let Ok(recent) = RECENT.lock() {
        if let Some((_, answer)) = recent.iter().find(|(t, _)| t == text) {
            return Some(*answer);
        }
    }
    let vector = vector_for(embedder, text)?;
    let answer = decide(&vector);
    if let Ok(mut recent) = RECENT.lock() {
        if recent.len() >= 8 {
            recent.pop_front();
        }
        recent.push_back((text.to_string(), answer));
    }
    Some(answer)
}

/// The last few deck answers: one message is asked about from several places.
static RECENT_DECK: Mutex<VecDeque<(String, bool)>> = Mutex::new(VecDeque::new());

/// Does this message ask GreenCube to make a slide deck? `None` while there is
/// no embedding router (Seed, not loaded yet, failed): the caller's word list
/// answers then. By meaning, not by words: the word list missed "could u do a
/// ppt of this no wps" and took "the presentation of the dish was amazing" for
/// a request; on 38 held-out messages it was right 28 times and this 38
/// (examples/deck_intent_eval.rs, 2026-10-07).
pub fn asks_for_deck(text: &str) -> Option<bool> {
    use crate::deck_intent_weights::{DECK_BIAS, DECK_DIM, DECK_WEIGHTS};
    let embedder = EMBEDDER.get()?;
    if crate::routing::normalize(text).is_empty() {
        return Some(false);
    }
    if let Ok(recent) = RECENT_DECK.lock() {
        if let Some((_, answer)) = recent.iter().find(|(t, _)| t == text) {
            return Some(*answer);
        }
    }
    let vector = vector_for(embedder, text)?;
    let answer = asks_for_deck_from(&vector, &DECK_WEIGHTS, DECK_BIAS, DECK_DIM);
    if let Ok(mut recent) = RECENT_DECK.lock() {
        if recent.len() >= 8 {
            recent.pop_front();
        }
        recent.push_back((text.to_string(), answer));
    }
    Some(answer)
}

/// Does this message ask for a drawing that teaches (a diagram, a graph, a
/// concept map, "show me visually")? `None` while there is no embedding router:
/// the word rules in `visual_intent` answer alone then. By meaning, beside
/// those rules, only when sure: over 220 blind messages the rules drew 98 of
/// 133 drawings asked for and the rules with this 119, for one more drawn when
/// none was wanted (examples/drawing_intent_eval.rs, 2026-11-06).
pub fn diagram_asked(text: &str) -> Option<bool> {
    use crate::drawing_intent_weights::{DRAWING_BIAS, DRAWING_FLOOR, DRAWING_WEIGHTS};
    let embedder = EMBEDDER.get()?;
    if crate::routing::normalize(text).is_empty() {
        return Some(false);
    }
    let vector = vector_for(embedder, text)?;
    Some(diagram_from(&vector, &DRAWING_WEIGHTS, &DRAWING_BIAS, DRAWING_FLOOR))
}

/// The head's softmax: DIAGRAM, PICTURE, NONE. True when DIAGRAM is at least
/// `floor` sure. Pure, for tests.
pub(crate) fn diagram_from<const D: usize>(vector: &[f32], weights: &[[f32; D]; 3], bias: &[f32; 3], floor: f32) -> bool {
    if vector.len() != D {
        return false;
    }
    let z: Vec<f32> = weights.iter().zip(bias).map(|(w, b)| w.iter().zip(vector).map(|(a, x)| a * x).sum::<f32>() + b).collect();
    let max = z.iter().cloned().fold(f32::MIN, f32::max);
    let e: Vec<f32> = z.iter().map(|v| (v - max).exp()).collect();
    let total: f32 = e.iter().sum();
    e[0] / total >= floor
}

/// Which source should answer a web question. Data sources answer their kind
/// in a second; the web answers anything, so it is also the answer whenever no
/// kind is sure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebKind {
    /// Scores, results, fixtures, tables, Formula 1: sports data.
    Sports,
    /// The price now of a share, a coin, a metal, oil, an index, or a rate.
    Market,
    /// The weather now or soon somewhere.
    Weather,
    /// What is happening lately with something.
    News,
    /// Who holds a position now: president, prime minister, CEO.
    Office,
    /// Everything else.
    Web,
}

impl WebKind {
    /// In the order of `scripts/routing/kind.tsv`'s labels and the weights.
    const ALL: [WebKind; 6] = [WebKind::Sports, WebKind::Market, WebKind::Weather, WebKind::News, WebKind::Office, WebKind::Web];
}

/// Which source should answer a web question, by meaning. `None` while there
/// is no embedding router (Seed, not loaded yet, failed): the sources' own word
/// lists decide then. The word lists sent 182 of 208 held-out questions to the
/// right source, this 204: they took "when is Easter" and "when does GTA 6 come
/// out" for sports and read 4 of 15 news questions as news
/// (examples/kind_eval.rs, scripts/routing/kind-heldout.tsv, 2026-10-10).
pub fn web_kind(text: &str) -> Option<WebKind> {
    let embedder = EMBEDDER.get()?;
    if crate::routing::normalize(text).is_empty() {
        return Some(WebKind::Web);
    }
    let vector = vector_for(embedder, text)?;
    Some(web_kind_from(&vector))
}

/// The trained softmax over the normalised embedding, WEB below the floor.
/// Pure, for tests.
/// Which card a message asks for: "flashcards", "quiz", "document" or "web
/// page", or none. `None` while there is no embedding router (Seed, not loaded
/// yet, failed): the word lists answer then. By meaning, not by words: the
/// word lists missed "make me a BMI calculator", "pls make study cards" and
/// "flahscards", and took "why did u make me flashcards" for a request. On 82
/// held-out messages they were right 61 times and this 80; on 437 real ones,
/// 422 and 433 (examples/card_intent_eval.rs, 2026-10-18).
pub fn card_asked_for(text: &str) -> Option<Option<&'static str>> {
    let embedder = EMBEDDER.get()?;
    if crate::routing::normalize(text).is_empty() {
        return Some(None);
    }
    let vector = vector_for(embedder, text)?;
    Some(card_from(&vector))
}

fn card_from(vector: &[f32]) -> Option<&'static str> {
    use crate::card_intent_weights::{CARD_BIAS, CARD_DIM, CARD_FLOOR, CARD_WEIGHTS};
    // The classifier's labels, in order; the last is "no card".
    const CARDS: [Option<&str>; 5] = [Some("flashcards"), Some("quiz"), Some("document"), Some("web page"), None];
    if vector.len() != CARD_DIM {
        return None;
    }
    let logits: Vec<f32> = CARD_WEIGHTS
        .iter()
        .zip(CARD_BIAS.iter())
        .map(|(w, b)| w.iter().zip(vector).map(|(a, x)| a * x).sum::<f32>() + b)
        .collect();
    let max = logits.iter().cloned().fold(f32::MIN, f32::max);
    let exp: Vec<f32> = logits.iter().map(|z| (z - max).exp()).collect();
    let total: f32 = exp.iter().sum();
    let (best, p) = exp.iter().enumerate().fold((4, 0.0f32), |acc, (i, &e)| if e / total > acc.1 { (i, e / total) } else { acc });
    if p >= CARD_FLOOR { CARDS[best] } else { None }
}

fn web_kind_from(vector: &[f32]) -> WebKind {
    use crate::kind_weights::{KIND_BIAS, KIND_DIM, KIND_FLOOR, KIND_WEIGHTS};
    if vector.len() != KIND_DIM {
        return WebKind::Web;
    }
    let logits: Vec<f32> = KIND_WEIGHTS
        .iter()
        .zip(KIND_BIAS.iter())
        .map(|(w, b)| w.iter().zip(vector).map(|(a, x)| a * x).sum::<f32>() + b)
        .collect();
    let max = logits.iter().cloned().fold(f32::MIN, f32::max);
    let exp: Vec<f32> = logits.iter().map(|z| (z - max).exp()).collect();
    let total: f32 = exp.iter().sum();
    let (best, p) = exp.iter().enumerate().fold((5, 0.0f32), |acc, (i, &e)| if e / total > acc.1 { (i, e / total) } else { acc });
    if p >= KIND_FLOOR { WebKind::ALL[best] } else { WebKind::Web }
}

/// The last few meanings read: the deck question is asked before a message is
/// sent and its route right after, about the same words — one embedding, not
/// two (~30 ms each on the processor).
static RECENT_VECTORS: Mutex<VecDeque<(String, Vec<f32>)>> = Mutex::new(VecDeque::new());

fn vector_for(embedder: &Mutex<Embedder>, text: &str) -> Option<Vec<f32>> {
    if let Ok(recent) = RECENT_VECTORS.lock() {
        if let Some((_, vector)) = recent.iter().find(|(t, _)| t == text) {
            return Some(vector.clone());
        }
    }
    let mut guard = embedder.lock().ok()?;
    let vector = embed(&mut guard, text)?;
    drop(guard);
    if let Ok(mut recent) = RECENT_VECTORS.lock() {
        if recent.len() >= 4 {
            recent.pop_front();
        }
        recent.push_back((text.to_string(), vector.clone()));
    }
    Some(vector)
}

/// The trained logistic layer over the normalised embedding. Pure, for tests.
fn asks_for_deck_from(vector: &[f32], weights: &[f32], bias: f32, dim: usize) -> bool {
    if vector.len() != dim {
        return false;
    }
    let z = weights.iter().zip(vector).map(|(w, x)| w * x).sum::<f32>() + bias;
    1.0 / (1.0 + (-z).exp()) >= 0.5
}

/// The subjects the app can draw, by meaning: each title embedded once, in the
/// background after the router loads, so no message waits for them.
static SUBJECTS: OnceLock<Vec<(&'static str, Vec<f32>)>> = OnceLock::new();

/// The subjects' vectors, made once offline (examples/drawing_intent_eval.rs,
/// WRITE_SUBJECTS) with the same model the app ships: computing them on the
/// user's machine took 16 s of processor (2026-11-07). Count and dimension,
/// then per vector a scale and its values as bytes.
static SHIPPED_SUBJECTS: &[u8] = include_bytes!("subject_vectors.bin");

/// The shipped vectors, when they match today's list of drawable subjects.
fn shipped_subjects() -> Option<Vec<(&'static str, Vec<f32>)>> {
    let subjects = crate::templates::drawable_subjects();
    let word = |at: usize| SHIPPED_SUBJECTS.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let (count, dim) = (word(0)?, word(4)?);
    if count != subjects.len() || dim != DIM || SHIPPED_SUBJECTS.len() != 8 + count * (4 + dim) {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for (i, (id, _)) in subjects.into_iter().enumerate() {
        let at = 8 + i * (4 + dim);
        let scale = f32::from_le_bytes(SHIPPED_SUBJECTS[at..at + 4].try_into().ok()?);
        let v: Vec<f32> = SHIPPED_SUBJECTS[at + 4..at + 4 + dim].iter().map(|b| *b as i8 as f32 * scale).collect();
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        out.push((id, v.iter().map(|x| x / norm).collect()));
    }
    Some(out)
}

/// The subjects' vectors as bytes, for shipping: a scale and 8-bit values each.
pub fn subject_vectors_bytes() -> Option<Vec<u8>> {
    let subjects = crate::templates::drawable_subjects();
    let mut out = Vec::new();
    out.extend((subjects.len() as u32).to_le_bytes());
    out.extend((DIM as u32).to_le_bytes());
    for (_, title) in subjects {
        let v = meaning(&title)?;
        let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-9);
        let scale = peak / 127.0;
        out.extend(scale.to_le_bytes());
        out.extend(v.iter().map(|x| ((x / scale).round().clamp(-127.0, 127.0) as i8) as u8));
    }
    Some(out)
}

/// The drawable subjects' vectors: the shipped ones, or, if the list of
/// subjects changed since they were made, computed here once (a few seconds).
pub fn prepare_subjects() {
    if SUBJECTS.get().is_some() {
        return;
    }
    if let Some(shipped) = shipped_subjects() {
        let _ = SUBJECTS.set(shipped);
        return;
    }
    if EMBEDDER.get().is_none() {
        return;
    }
    let started = std::time::Instant::now();
    let vectors: Vec<(&'static str, Vec<f32>)> = crate::templates::drawable_subjects().into_iter().filter_map(|(id, title)| Some((id, meaning(&title)?))).collect();
    log::info!("Router: {} drawable subjects ready in {} ms", vectors.len(), started.elapsed().as_millis());
    let _ = SUBJECTS.set(vectors);
}

pub fn subjects_ready() -> bool {
    SUBJECTS.get().is_some()
}

/// Whether the shipped vectors match today's subjects (a test keeps them so).
pub fn shipped_subjects_match() -> bool {
    shipped_subjects().is_some()
}

/// The drawable subject closest in meaning to a text: its id, its similarity,
/// and the best similarity of any other subject (how clear the choice is).
pub fn nearest_subject(text: &str) -> Option<(&'static str, f32, f32)> {
    let subjects = SUBJECTS.get()?;
    let v = meaning(text)?;
    let mut best: Option<(&'static str, f32)> = None;
    let mut by_id: Vec<(&'static str, f32)> = Vec::new();
    for (id, s) in subjects {
        let sim: f32 = v.iter().zip(s).map(|(a, b)| a * b).sum();
        match by_id.iter_mut().find(|(i, _)| i == id) {
            Some((_, top)) => *top = top.max(sim),
            None => by_id.push((id, sim)),
        }
        if best.is_none_or(|(_, b)| sim > b) {
            best = Some((id, sim));
        }
    }
    let (id, score) = best?;
    let second = by_id.iter().filter(|(i, _)| *i != id).map(|(_, s)| *s).fold(f32::MIN, f32::max);
    Some((id, score, second))
}

/// What a text means, for comparing it with another (EmbeddingGemma's
/// sentence-similarity task, not the routing one), normalised so the dot
/// product of two is their similarity. `None` without the embedding router.
pub fn meaning(text: &str) -> Option<Vec<f32>> {
    let embedder = EMBEDDER.get()?;
    let mut guard = embedder.lock().ok()?;
    embed_with(&mut guard, "task: sentence similarity | query: ", text)
}

/// A message for a classifier (EmbeddingGemma's classification prompt). `None` without the
/// embedding router.
pub fn for_classifier(text: &str) -> Option<Vec<f32>> {
    let embedder = EMBEDDER.get()?;
    let mut guard = embedder.lock().ok()?;
    embed_with(&mut guard, "task: classification | query: ", text)
}

/// A question, for finding the passages of a file that answer it (EmbeddingGemma's
/// retrieval query prompt). `None` without the embedding router.
pub fn search_query(text: &str) -> Option<Vec<f32>> {
    let embedder = EMBEDDER.get()?;
    let mut guard = embedder.lock().ok()?;
    embed_with(&mut guard, "task: search result | query: ", text)
}

/// Passages of a file, as retrieval compares them with `search_query`, in order (None
/// for one that could not be read). Kept for the session by their text, so a file asked
/// about again is not read again. Read with every core, then back to two: picking
/// passages happens before the engine writes, and two threads took 18 s for a 74k-character
/// handbook (14 Nov).
const PACK_TOKENS: u32 = 2048;
const PACK_SEQS: usize = 8;

/// The context passages are read with: its own, made on the first file question and
/// kept, so routing's small one is never held up or made bigger (the app froze twice
/// when routing shared a 2,048-token context, robot 14 Nov).
struct PassageReader(LlamaContext<'static>);
// SAFETY: as Embedder: one thread at a time, through the Mutex.
unsafe impl Send for PassageReader {}
static PASSAGE_READER: OnceLock<Mutex<Option<PassageReader>>> = OnceLock::new();

pub fn passages(texts: &[String]) -> Vec<Option<Vec<f32>>> {
    passages_within(texts, std::time::Duration::from_secs(10))
}

/// `passages`, stopping after `limit`: what is not read by then stays None. In the app
/// the first question on a 27-page handbook took ~40 s longer than off it (Cube 4B on
/// the same card, robot 14 Nov); a question never waits more than this for it.
pub fn passages_within(texts: &[String], limit: std::time::Duration) -> Vec<Option<Vec<f32>>> {
    let started = std::time::Instant::now();
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<HashMap<u64, Vec<f32>>>> = OnceLock::new();
    let key = |text: &str| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        h.finish()
    };
    let seen = SEEN.get_or_init(|| Mutex::new(HashMap::new()));
    let mut out: Vec<Option<Vec<f32>>> = texts.iter().map(|t| seen.lock().ok().and_then(|m| m.get(&key(t)).cloned())).collect();
    if out.iter().all(Option::is_some) {
        return out;
    }
    // The model only, the routing lock let go at once: routing never waits behind a file.
    let Some(model) = EMBEDDER.get().and_then(|e| e.lock().ok().map(|g| g.1)) else { return out };
    let Ok(backend) = crate::runtime::shared_backend() else { return out };
    let cores: i32 = std::env::var("GREENCUBE_PASSAGE_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let params = LlamaContextParams::default()
        .with_n_ctx(std::num::NonZeroU32::new(PACK_TOKENS))
        .with_n_batch(PACK_TOKENS)
        .with_n_ubatch(PACK_TOKENS)
        .with_n_seq_max(PACK_SEQS as u32)
        .with_n_threads(cores)
        .with_n_threads_batch(cores)
        .with_embeddings(true);
    let reader = PASSAGE_READER.get_or_init(|| Mutex::new(None));
    let Ok(mut slot) = reader.lock() else { return out };
    if slot.is_none() {
        match model.new_context(backend, params) {
            Ok(ctx) => *slot = Some(PassageReader(ctx)),
            Err(error) => {
                log::warn!("Router: no context to read passages with: {error}");
                return out;
            }
        }
    }
    let Some(PassageReader(ctx)) = slot.as_mut() else { return out };
    // Up to eight passages a pass, each its own sequence: one pass for each passage
    // cost ~85 ms apiece, mostly the pass itself.
    let missing: Vec<usize> = (0..texts.len()).filter(|&i| out[i].is_none()).collect();
    let mut at = 0;
    while at < missing.len() {
        if started.elapsed() > limit {
            log::info!("Router: read {at} of {} passages in {} ms, the rest left for later", missing.len(), started.elapsed().as_millis());
            break;
        }
        let mut pack: Vec<(usize, Vec<llama_cpp_2::token::LlamaToken>)> = Vec::new();
        let mut used = 0usize;
        while at < missing.len() && pack.len() < PACK_SEQS {
            let i = missing[at];
            let Ok(tokens) = model.str_to_token(&format!("title: none | text: {}", texts[i]), AddBos::Always) else {
                at += 1;
                continue;
            };
            let tokens: Vec<_> = tokens.into_iter().take(250).collect();
            if !pack.is_empty() && used + tokens.len() > PACK_TOKENS as usize {
                break;
            }
            used += tokens.len();
            pack.push((i, tokens));
            at += 1;
        }
        if pack.is_empty() {
            break;
        }
        ctx.clear_kv_cache();
        let mut batch = LlamaBatch::new(used.max(1), pack.len() as i32);
        let mut ok = true;
        for (seq, (_, tokens)) in pack.iter().enumerate() {
            for (pos, &token) in tokens.iter().enumerate() {
                ok &= batch.add(token, pos as i32, &[seq as i32], true).is_ok();
            }
        }
        let decoded = ok && ctx.decode(&mut batch).map_err(|e| log::warn!("Router: passages pass failed: {e}")).is_ok();
        if !decoded && (!ok || ctx.encode(&mut batch).map_err(|e| log::warn!("Router: passages encode failed: {e}")).is_err()) {
            continue;
        }
        for (seq, (i, _)) in pack.iter().enumerate() {
            let v = match ctx.embeddings_seq_ith(seq as i32) {
                Ok(v) => v,
                Err(e) => {
                    log::warn!("Router: no meaning for passage {seq}: {e}");
                    continue;
                }
            };
            if v.len() != DIM {
                continue;
            }
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
            let v: Vec<f32> = v.iter().map(|x| x / norm).collect();
            if let Ok(mut m) = seen.lock() {
                if m.len() > 20_000 {
                    m.clear();
                }
                m.insert(key(&texts[*i]), v.clone());
            }
            out[*i] = Some(v);
        }
    }
    drop(slot);
    log::info!("Router: {} passages read in {} ms ({} already known)", missing.len(), started.elapsed().as_millis(), texts.len() - missing.len());
    out
}

fn embed(embedder: &mut Embedder, text: &str) -> Option<Vec<f32>> {
    embed_with(embedder, PREFIX, text)
}

fn embed_with(embedder: &mut Embedder, prefix: &str, text: &str) -> Option<Vec<f32>> {
    let Embedder(ctx, model) = embedder;
    let tokens = model.str_to_token(&format!("{prefix}{text}"), AddBos::Always).ok()?;
    let tokens = &tokens[..tokens.len().min(510)];
    ctx.clear_kv_cache();
    let mut batch = LlamaBatch::new(tokens.len(), 1);
    for (i, &token) in tokens.iter().enumerate() {
        batch.add(token, i as i32, &[0], true).ok()?;
    }
    if ctx.decode(&mut batch).is_err() {
        ctx.encode(&mut batch).ok()?;
    }
    let v = ctx.embeddings_seq_ith(0).ok()?;
    if v.len() != DIM {
        return None;
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    Some(v.iter().map(|x| x / norm).collect())
}

/// The trained softmax over the normalised embedding. Pure, for tests.
fn decide(vector: &[f32]) -> Option<(Route, f32)> {
    let logits: Vec<f32> = WEIGHTS
        .iter()
        .zip(BIAS.iter())
        .map(|(w, b)| w.iter().zip(vector).map(|(a, x)| a * x).sum::<f32>() + b)
        .collect();
    let probs = crate::routing::softmax(logits.try_into().ok()?);
    let (best, p) = probs.iter().enumerate().fold((0, 0.0f32), |acc, (i, &p)| if p > acc.1 { (i, p) } else { acc });
    (p >= CONFIDENCE_FLOOR).then(|| (Route::ALL[best], p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_decided_before_the_model_is_loaded() {
        assert_eq!(classify("what is the bitcoin price"), None);
    }

    #[test]
    fn a_flat_vector_asks_for_no_deck() {
        use crate::deck_intent_weights::{DECK_BIAS, DECK_DIM, DECK_WEIGHTS};
        // Nothing to read: the bias alone must not make a deck request.
        assert!(!asks_for_deck_from(&vec![0.0f32; DECK_DIM], &DECK_WEIGHTS, DECK_BIAS, DECK_DIM));
        assert_eq!(asks_for_deck("make me a ppt on china"), None, "no router loaded in tests");
    }

    #[test]
    fn a_flat_vector_asks_for_no_card() {
        use crate::card_intent_weights::CARD_DIM;
        // Nothing to read, or a vector of the wrong size: no card, never a guess.
        assert_eq!(card_from(&vec![0.0f32; CARD_DIM]), None);
        assert_eq!(card_from(&[0.5f32; 3]), None);
        assert_eq!(card_asked_for("make me flashcards"), None, "no router loaded in tests");
    }

    #[test]
    fn a_flat_vector_is_a_web_question() {
        use crate::kind_weights::KIND_DIM;
        // Nothing to read: only the biases speak, and they must send it to the
        // web, which can answer anything, never to one data source.
        assert_eq!(web_kind_from(&vec![0.0f32; KIND_DIM]), WebKind::Web);
        assert_eq!(web_kind_from(&[0.5, 0.5]), WebKind::Web, "a vector of the wrong size");
        assert_eq!(web_kind("liverpool score"), None, "no router loaded in tests");
    }

    #[test]
    fn a_flat_vector_is_not_a_confident_route() {
        // With nothing to read only the biases speak, and they must never
        // reach the floor on their own: an empty meaning is not a route.
        assert_eq!(decide(&vec![0.0f32; DIM]), None);
    }
}
