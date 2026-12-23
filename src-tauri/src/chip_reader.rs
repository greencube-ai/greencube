//! Long texts on a PC whose processor writes faster than its built-in graphics.
//!
//! Such a chip can still READ two to three times as fast (Gemma E4B on an Intel Core
//! Ultra 5 125U, 3,700 tokens: 55 s on the processor, 25 s this way, 23 Dec). So for a
//! long text the engine is loaded on the chip for a moment, reads there, and hands the
//! conversation's memory to the processor, which reads the last words and writes. The
//! chip's copy is gone before the first word of the answer.
//!
//! It is one more way to read, never a condition for an answer: no room, a failure or a
//! chip that turns out slower all lead back to the processor.

use crate::inference::{context_params_at, graphics_is_integrated};
use anyhow::{Context, Result};
use llama_cpp_2::{
    context::{session::LlamaStateSeqFlags, LlamaContext},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaModel},
};
use std::{num::NonZeroU32, sync::Mutex, time::Instant};

/// Left for the processor: it must read the last word itself to start writing.
pub(crate) const LAST_WORDS: usize = 32;
/// Shorter than this, loading the copy costs more than any chip saves.
const SHORTEST: usize = 1_024;
/// Tried without knowing the chip's speed only when there is this much to gain.
const WORTH_FINDING_OUT: usize = 2_048;
/// The chip has to save at least a fifth of the wait.
const CLEARLY_FASTER: f64 = 0.8;
/// A timed read shorter than this says little about the speed.
const TIMED_FROM: usize = 256;

/// Reading speeds of the engine in memory, as measured while answering.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Pace {
    /// Tokens a second.
    processor: Option<f64>,
    chip: Option<f64>,
    /// Loading the chip's copy.
    load_secs: f64,
    /// It failed here: not tried again until the engine is loaded anew.
    refused: bool,
}

struct Resident {
    model_key: usize,
    path: String,
    pace: Pace,
}

static RESIDENT: Mutex<Option<Resident>> = Mutex::new(None);

fn with_pace<T>(model_key: usize, use_it: impl FnOnce(&mut Resident) -> T) -> Option<T> {
    let mut resident = RESIDENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    resident.as_mut().filter(|r| r.model_key == model_key).map(use_it)
}

/// The engine that answers was just loaded wholly on the processor.
pub(crate) fn engine_on_processor(model: &LlamaModel, path: &str) {
    let resident = Resident { model_key: model.identity_key(), path: path.to_string(), pace: Pace::default() };
    *RESIDENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(resident);
}

/// The processor read `tokens` in `secs`.
pub(crate) fn processor_read(model_key: usize, tokens: usize, secs: f64) {
    if tokens >= TIMED_FROM && secs > 0.0 {
        with_pace(model_key, |r| r.pace.processor = Some(tokens as f64 / secs));
    }
}

/// Not again with this engine: it went wrong.
pub(crate) fn refuse(model_key: usize) {
    with_pace(model_key, |r| r.pace.refused = true);
}

/// Whether the chip should read these `tokens`, from what was measured so far.
fn worth_it(tokens: usize, pace: Pace) -> bool {
    if pace.refused || tokens < SHORTEST {
        return false;
    }
    match (pace.processor, pace.chip) {
        (Some(processor), Some(chip)) => {
            let n = tokens as f64;
            pace.load_secs + n / chip < CLEARLY_FASTER * n / processor
        }
        _ => tokens >= WORTH_FINDING_OUT,
    }
}

/// The engine's copy on the chip, with the conversation it is reading.
pub(crate) struct ChipReader {
    // Declared first: dropped before the model it borrows.
    ctx: LlamaContext<'static>,
    _model: Box<LlamaModel>,
    model_key: usize,
    processor: Option<f64>,
    warmed_up: bool,
    /// Tokens timed, and how long they took.
    read: usize,
    reading_secs: f64,
}

impl ChipReader {
    /// The chip ready to go on from what `target` has read, or `None` when the processor
    /// should read by itself: `total` tokens, of which `reused` are already there.
    pub(crate) fn open(
        backend: &LlamaBackend,
        model: &LlamaModel,
        target: &LlamaContext,
        quantized_kv: bool,
        reused: usize,
        total: usize,
    ) -> Option<Self> {
        let model_key = model.identity_key();
        let (path, pace) = with_pace(model_key, |r| (r.path.clone(), r.pace))?;
        if !worth_it(total - reused, pace)
            || !graphics_is_integrated()
            || crate::runtime::gpu_offload_disabled()
            || std::env::var("GREENCUBE_CHIP_READS").is_ok_and(|v| v.trim() == "0")
        {
            return None;
        }
        // Only the text has to fit here, not the whole conversation window.
        let window = (total as u32 + 256).next_multiple_of(1_024);
        match Self::load(backend, &path, target, quantized_kv, window, reused) {
            Ok(Some((ctx, copy, load_secs))) => {
                with_pace(model_key, |r| r.pace.load_secs = load_secs);
                log::info!("Reading {} tokens on the graphics chip (its copy loaded in {load_secs:.1} s)", total - reused);
                Some(Self { ctx, _model: copy, model_key, processor: pace.processor, warmed_up: false, read: 0, reading_secs: 0.0 })
            }
            Ok(None) => None,
            Err(error) => {
                log::warn!("The graphics chip could not read for the processor ({error}); not trying again with this engine");
                refuse(model_key);
                None
            }
        }
    }

    #[allow(clippy::type_complexity)]
    fn load(
        backend: &LlamaBackend,
        path: &str,
        target: &LlamaContext,
        quantized_kv: bool,
        window: u32,
        reused: usize,
    ) -> Result<Option<(LlamaContext<'static>, Box<LlamaModel>, f64)>> {
        // The same cache as the processor's, or it could not take it over.
        let context = || {
            context_params_at(window, quantized_kv)
                .with_n_ctx(NonZeroU32::new(window))
                .with_flash_attention_policy(1)
                .with_op_offload(true)
        };
        let on_chip = || LlamaModelParams::default().with_n_gpu_layers(999).with_no_host(true);
        // llama.cpp's own count of what the chip will take, without taking it.
        let needs = {
            let plan = LlamaModel::load_from_file(backend, path, &on_chip().with_no_alloc(true))?;
            let planned = plan.new_context(backend, context())?;
            planned.card_bytes() as u64
        };
        if !crate::runtime::room_for_a_moment(needs) {
            log::info!("The processor reads this by itself: a copy on the graphics chip needs {} MB", needs >> 20);
            return Ok(None);
        }
        let started = Instant::now();
        let copy = Box::new(LlamaModel::load_from_file(backend, path, &on_chip().with_use_mmap(true))?);
        crate::runtime::give_back_file_pages();
        // SAFETY: the box keeps the model at this address, and `ChipReader` drops the
        // context before the box.
        let fixed: &'static LlamaModel = unsafe { &*std::ptr::from_ref::<LlamaModel>(&copy) };
        let mut ctx = fixed.new_context(backend, context())?;
        if reused > 0 {
            let before = target.state_seq_get(0, LlamaStateSeqFlags::empty()).context("copy what was read before")?;
            ctx.state_seq_set(&before, 0).context("give the chip what was read before")?;
        }
        Ok(Some((ctx, copy, started.elapsed().as_secs_f64())))
    }

    /// Read `batch`, which must ask for the scores of its last word. They have to be real
    /// numbers: some drivers compute nonsense without an error, and the processor would
    /// write it.
    pub(crate) fn read(&mut self, batch: &mut LlamaBatch) -> Result<()> {
        let started = Instant::now();
        self.ctx.decode(batch)?;
        anyhow::ensure!(sane(self.ctx.get_logits()), "its scores are not usable");
        // The first piece can include one-off work of the graphics driver.
        if std::mem::replace(&mut self.warmed_up, true) {
            self.read += batch.n_tokens() as usize;
            self.reading_secs += started.elapsed().as_secs_f64();
        }
        Ok(())
    }

    pub(crate) fn ctx(&self) -> &LlamaContext<'static> {
        &self.ctx
    }

    /// Slower than the processor after all: hand over now.
    pub(crate) fn falls_behind(&self) -> bool {
        self.read >= SHORTEST && self.processor.is_some_and(|processor| (self.read as f64) < processor * self.reading_secs)
    }

    /// Give everything read to the processor's context. The chip's copy goes with `self`.
    pub(crate) fn hand_over(self, target: &mut LlamaContext) -> Result<()> {
        let state = self.ctx.state_seq_get(0, LlamaStateSeqFlags::empty()).context("take what the chip read")?;
        target.state_seq_set(&state, 0).context("give it to the processor")?;
        if self.read >= TIMED_FROM {
            let speed = self.read as f64 / self.reading_secs.max(0.001);
            with_pace(self.model_key, |r| r.pace.chip = Some(speed));
            log::info!("The graphics chip read at {speed:.0} tokens a second; the processor goes on");
        }
        Ok(())
    }
}

/// Real scores: every one a number, and not all the same.
fn sane(scores: &[f32]) -> bool {
    scores.iter().all(|s| s.is_finite()) && scores.windows(2).any(|pair| pair[0] != pair[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pace(processor: f64, chip: f64, load_secs: f64) -> Pace {
        Pace { processor: Some(processor), chip: Some(chip), load_secs, refused: false }
    }

    #[test]
    fn a_faster_chip_reads_long_texts_and_leaves_short_ones() {
        let e4b = pace(67.0, 175.0, 3.3);
        assert!(!worth_it(400, e4b));
        assert!(worth_it(1_500, e4b));
        assert!(worth_it(12_000, e4b));
        // A slow disk: the copy only pays off on a longer text.
        let slow_disk = pace(67.0, 175.0, 25.0);
        assert!(!worth_it(3_000, slow_disk));
        assert!(worth_it(12_000, slow_disk));
    }

    #[test]
    fn a_chip_no_faster_than_the_processor_is_left_alone() {
        assert!(!worth_it(30_000, pace(100.0, 100.0, 1.0)));
        assert!(!worth_it(30_000, pace(100.0, 115.0, 1.0)));
    }

    #[test]
    fn an_unknown_chip_is_tried_once_there_is_enough_to_gain() {
        assert!(!worth_it(1_500, Pace::default()));
        assert!(worth_it(2_048, Pace::default()));
        assert!(worth_it(2_048, Pace { processor: Some(60.0), ..Pace::default() }));
        assert!(!worth_it(50_000, Pace { refused: true, ..Pace::default() }));
    }

    #[test]
    fn broken_scores_are_never_handed_over() {
        assert!(sane(&[0.1, -3.0, 7.5]));
        assert!(!sane(&[0.0, 0.0, 0.0]));
        assert!(!sane(&[0.1, f32::NAN, 2.0]));
        assert!(!sane(&[0.1, f32::INFINITY]));
    }
}
