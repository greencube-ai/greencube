use crate::llm_text::ModelText;
use std::num::NonZeroU32;

use anyhow::{Context, Result};
use llama_cpp_2::{
    context::params::LlamaContextParams,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::LlamaModel,
    mtmd::{mtmd_default_marker, MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText},
};

use crate::runtime;

const VISION_INSTRUCTION: &str = "Transcribe ALL text visible in this image exactly as written, preserving line breaks, lists, and structure. Include every word, number, formula, and symbol you can read. For a chart or table, pair each label with its value on its own line. If the image contains no readable text, then briefly describe what it shows.";
const AUDIO_INSTRUCTION: &str = "Transcribe this audio recording exactly as spoken, as plain text. If nothing is spoken, briefly describe what you hear instead.";

/// Visual tokens allowed per image. Gemma 4 accepts 70, 140, 280, 560 or 1120;
/// a bigger budget is a sharper look at the picture and a longer wait. -1 asks
/// the model for its own default.
///
/// This number matters most for the picture people actually send a study app: a
/// photo of a whiteboard or a page of notes. Measured on a 3223x2418 photo of a
/// chemistry board (2026-09-18) with `gemma_vision_probe`.
const DEFAULT_IMAGE_TOKENS: i32 = -1;

/// Words a single caption may run to. Enough for a full whiteboard or a page of
/// handwritten notes; see the cap note in `caption_one`.
const MAX_TOKENS: i32 = 900;

/// The words asking for the transcription. Overridable only so phrasings can be
/// compared against real photos (see `gemma_vision_probe`).
fn vision_instruction() -> String {
    std::env::var("GREENCUBE_VISION_INSTRUCTION")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| VISION_INSTRUCTION.to_string())
}

fn image_token_budget() -> i32 {
    std::env::var("GREENCUBE_IMAGE_TOKENS")
        .ok()
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|tokens| *tokens > 0)
        .unwrap_or(DEFAULT_IMAGE_TOKENS)
}

/// What kind of media a slot carries. Audio rides the exact same mtmd chunk
/// pipeline as images — only the bitmap constructor and the instruction differ.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Audio,
}

/// Per-engine vision prompt + stop text. Vision models don't share a chat
/// format: moondream wants a completion ("Question:/Answer:"), Gemma wants its
/// its publisher-provided chat turns and stop marker. Wrapping Gemma in the
/// moondream format made it never hit a stop token and ramble to the token cap
/// (the repeated-caption bug). This is the vision half of the engine mount.
struct VisionPrompt {
    text: String,
    stop_marker: &'static str,
}

fn vision_prompt_for(
    model: &LlamaModel,
    model_path: &str,
    marker: &str,
    kind: MediaKind,
) -> VisionPrompt {
    let mut instruction = match kind {
        MediaKind::Image => vision_instruction(),
        MediaKind::Audio => AUDIO_INSTRUCTION.to_string(),
    };
    instruction.push_str(&crate::policy::local_media_policy_instruction(model_path));
    if crate::models::ChatFormat::for_model_path(model_path).is_gemma() {
        let mut system = "You are GreenCube's private on-device media reader. Transcribe or describe the supplied media directly, accurately, and without editorial commentary.".to_string();
        system.push_str(&crate::policy::local_response_policy_addendum(model_path));
        let user = format!("{marker}\n{instruction}");
        let text = crate::models::render_chat_prompt(Some(model), model_path, &system, &[], &user)
            .or_else(|_| crate::models::render_chat_prompt(None, model_path, &system, &[], &user))
            .unwrap_or(user);
        VisionPrompt {
            text,
            stop_marker: "<turn|>",
        }
    } else {
        VisionPrompt {
            text: format!("{marker}\n\nQuestion: {instruction}\n\nAnswer:"),
            stop_marker: "\n\nQuestion:",
        }
    }
}

/// True when the generated tail is an immediate 3x repeat of a short chunk — the
/// model is looping. Stops junk early (and saves the user waiting). Byte-window
/// comparison, so it can never panic on a UTF-8 char boundary.
fn is_looping(s: &str) -> bool {
    let b = s.as_bytes();
    let n = b.len();
    for period in [8usize, 12, 16, 24, 32, 48] {
        if n >= period * 3
            && b[n - period..] == b[n - 2 * period..n - period]
            && b[n - 2 * period..n - period] == b[n - 3 * period..n - 2 * period]
        {
            return true;
        }
    }
    false
}

/// Magic prefix that switches the `--vision-worker` stdin protocol to BATCH
/// mode: `GCV1` + u32-LE image count + per image (u32-LE length + raw bytes).
/// Without the prefix, the whole of stdin is one image (single mode).
/// Re-export so app state can hold the cached projector without importing
/// llama_cpp_2 directly.
pub type MtmdContextHolder = MtmdContext;

pub const VISION_BATCH_MAGIC: &[u8; 4] = b"GCV1";

/// GCV2 = mixed-media batch framing: u32-LE count, then per item
/// (u8 kind: 0=image 1=audio) + u32-LE length + raw bytes.
pub const MEDIA_BATCH_MAGIC: &[u8; 4] = b"GCV2";

/// Progress events from a vision run. Stages + per-image starts let the UI
/// show LIVE status ("Loading the image reader…", "Reading image 3…") — the
/// window may be slow, but it must never look frozen.
pub enum VisionEvent {
    Stage(&'static str),
    ImageStart(usize),
    ImageDone(usize, std::result::Result<String, String>),
}

/// Entry point for the `--vision-worker` sidecar process. Single mode: read
/// one image from stdin, print the caption to stdout, exit 0. Batch mode
/// (stdin starts with GCV1 framing): load the model ONCE, caption every
/// image, and print one JSON line per image (`{"i":0,"ok":true,"text":"…"}`)
/// so the parent can stream per-image progress. Any native abort kills only
/// this process — the app just sees our exit status.
pub fn run_vision_worker(model_path: &str, mmproj_path: &str) -> i32 {
    use std::io::{Read, Write};

    // Debug-CRT asserts (e.g. double-close deep in a native loader) pop a
    // MODAL DIALOG on Windows debug builds and block this worker until someone
    // clicks it. Route them to stderr instead so the worker dies fast and the
    // parent's fallback logic takes over. Release builds have no such dialogs.
    #[cfg(all(windows, debug_assertions))]
    unsafe {
        extern "C" {
            fn _set_error_mode(mode: i32) -> i32;
        }
        const OUT_TO_STDERR: i32 = 1;
        let _ = _set_error_mode(OUT_TO_STDERR);
    }

    let mut input = Vec::new();
    if let Err(e) = std::io::stdin().read_to_end(&mut input) {
        eprintln!("vision-worker: failed to read image from stdin: {e}");
        return 2;
    }
    if input.is_empty() {
        eprintln!("vision-worker: received no image bytes");
        return 2;
    }

    // --- Mixed-media batch mode (GCV2: images + audio) -----------------------
    if input.len() > 8 && &input[0..4] == MEDIA_BATCH_MAGIC {
        let items = match parse_media_frames(&input[4..]) {
            Ok(items) => items,
            Err(e) => {
                eprintln!("vision-worker: bad media framing: {e}");
                return 2;
            }
        };
        let stdout = std::io::stdout();
        let write_line = |line: serde_json::Value| {
            let mut lock = stdout.lock();
            let _ = writeln!(lock, "{line}");
            let _ = lock.flush();
        };
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            let stdout = std::io::stdout();
            let mut lock = stdout.lock();
            let _ = writeln!(lock, "{}", serde_json::json!({ "hb": "alive" }));
            let _ = lock.flush();
        });
        let result = describe_media(&items, model_path, mmproj_path, |event| {
            let line = match event {
                VisionEvent::Stage(stage) => serde_json::json!({ "hb": stage }),
                VisionEvent::ImageStart(index) => {
                    serde_json::json!({ "hb": "image-start", "i": index })
                }
                VisionEvent::ImageDone(index, Ok(text)) => {
                    serde_json::json!({ "i": index, "ok": true, "text": text })
                }
                VisionEvent::ImageDone(index, Err(e)) => {
                    serde_json::json!({ "i": index, "ok": false, "error": e })
                }
            };
            write_line(line);
        });
        return match result {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("vision-worker: {e:#}");
                1
            }
        };
    }

    // --- Batch mode ---------------------------------------------------------
    if input.len() > 8 && &input[0..4] == VISION_BATCH_MAGIC {
        let images = match parse_batch_frames(&input[4..]) {
            Ok(images) => images,
            Err(e) => {
                eprintln!("vision-worker: bad batch framing: {e}");
                return 2;
            }
        };
        let stdout = std::io::stdout();
        let write_line = |line: serde_json::Value| {
            let mut lock = stdout.lock();
            let _ = writeln!(lock, "{line}");
            let _ = lock.flush();
        };

        // Time-based heartbeat: the parent kills us after ~30s of SILENCE, so
        // pulse "alive" every 10s for as long as this process breathes. A slow
        // image is fine; a silent one is dead. (Thread dies with the process.)
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            let stdout = std::io::stdout();
            let mut lock = stdout.lock();
            let _ = writeln!(lock, "{}", serde_json::json!({ "hb": "alive" }));
            let _ = lock.flush();
        });

        let result = describe_images(&images, model_path, mmproj_path, |event| {
            let line = match event {
                VisionEvent::Stage(stage) => serde_json::json!({ "hb": stage }),
                VisionEvent::ImageStart(index) => {
                    serde_json::json!({ "hb": "image-start", "i": index })
                }
                VisionEvent::ImageDone(index, Ok(text)) => {
                    serde_json::json!({ "i": index, "ok": true, "text": text })
                }
                VisionEvent::ImageDone(index, Err(e)) => {
                    serde_json::json!({ "i": index, "ok": false, "error": e })
                }
            };
            write_line(line);
        });
        return match result {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("vision-worker: {e:#}");
                1
            }
        };
    }

    // --- Single mode ---------------------------------------------------------
    match describe_image(&input, model_path, mmproj_path) {
        Ok(caption) => {
            // stdout carries ONLY the caption; llama.cpp chatter goes to stderr.
            print!("{caption}");
            0
        }
        Err(e) => {
            eprintln!("vision-worker: {e:#}");
            1
        }
    }
}

/// Decode the GCV2 mixed-media framing: u32-LE count, then per item a kind
/// byte (0=image, 1=audio) + u32-LE length + bytes. Strictly validated.
fn parse_media_frames(data: &[u8]) -> Result<Vec<(MediaKind, Vec<u8>)>> {
    let read_u32 = |slice: &[u8], at: usize| -> Result<u32> {
        let bytes: [u8; 4] = slice
            .get(at..at + 4)
            .context("frame header out of bounds")?
            .try_into()
            .context("frame header slice")?;
        Ok(u32::from_le_bytes(bytes))
    };

    let count = read_u32(data, 0)? as usize;
    if count == 0 || count > 256 {
        anyhow::bail!("unreasonable media count: {count}");
    }
    let mut items = Vec::with_capacity(count);
    let mut cursor = 4usize;
    for _ in 0..count {
        let kind = match data.get(cursor).copied() {
            Some(0) => MediaKind::Image,
            Some(1) => MediaKind::Audio,
            other => anyhow::bail!("unknown media kind byte: {other:?}"),
        };
        cursor += 1;
        let len = read_u32(data, cursor)? as usize;
        cursor += 4;
        let bytes = data
            .get(cursor..cursor + len)
            .context("media frame out of bounds")?;
        items.push((kind, bytes.to_vec()));
        cursor += len;
    }
    Ok(items)
}

/// Decode the GCV1 batch framing: u32-LE count, then per image u32-LE length
/// + bytes. Strictly validated — a malformed frame is a protocol error, never
/// a panic.
fn parse_batch_frames(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    let read_u32 = |slice: &[u8], at: usize| -> Result<u32> {
        let bytes: [u8; 4] = slice
            .get(at..at + 4)
            .context("frame header out of bounds")?
            .try_into()
            .context("frame header slice")?;
        Ok(u32::from_le_bytes(bytes))
    };

    let count = read_u32(data, 0)? as usize;
    if count == 0 || count > 256 {
        anyhow::bail!("unreasonable image count: {count}");
    }
    let mut images = Vec::with_capacity(count);
    let mut cursor = 4usize;
    for _ in 0..count {
        let len = read_u32(data, cursor)? as usize;
        cursor += 4;
        let bytes = data
            .get(cursor..cursor + len)
            .context("image frame out of bounds")?;
        images.push(bytes.to_vec());
        cursor += len;
    }
    Ok(images)
}

/// Caption a batch of images with ONE model load. This is what makes "a
/// student drops 20 photos" calm: the expensive part (multi-GB model + mmproj
/// into RAM) happens once, then each image only pays its own encode/decode.
/// Per-image failures are delivered through `on_result` and never abort the
/// rest of the batch; the returned Err is reserved for setup failures (model
/// or projector could not load at all).
pub fn describe_images(
    images: &[Vec<u8>],
    model_path: &str,
    mmproj_path: &str,
    on_event: impl FnMut(VisionEvent),
) -> Result<()> {
    let items: Vec<(MediaKind, Vec<u8>)> = images
        .iter()
        .map(|bytes| (MediaKind::Image, bytes.clone()))
        .collect();
    describe_media(&items, model_path, mmproj_path, on_event)
}

/// Caption/transcribe a batch of mixed media with ONE model load. Images and
/// audio share the load, the projector, the loop, the events, the sidecar,
/// the watchdog — audio is a new sense on the same nervous system, not a new
/// subsystem. Per-item failures never abort the batch.
pub fn describe_media(
    items: &[(MediaKind, Vec<u8>)],
    model_path: &str,
    mmproj_path: &str,
    mut on_event: impl FnMut(VisionEvent),
) -> Result<()> {
    on_event(VisionEvent::Stage("loading-model"));
    let loaded = runtime::load_model(model_path).context("Failed to load vision model")?;
    log::info!(
        "Media model load path selected: {} ({} item(s))",
        loaded.acceleration.label(),
        items.len()
    );
    let backend = loaded.backend;
    let model = loaded.model;

    on_event(VisionEvent::Stage("loading-projector"));
    // How much detail the model is allowed to see in a picture, as visual
    // tokens. The library default is modest, and a photo of a whiteboard came
    // back as the single word "Carbohydrates" (2026-09-18) — a board covered in
    // chemistry, squeezed into too few tokens to read. Gemma 4 accepts 70, 140,
    // 280, 560 or 1120; more tokens means more of the writing survives, and more
    // time. Overridable for measurement with GREENCUBE_IMAGE_TOKENS.
    let mut mtmd_params = MtmdContextParams::default();
    mtmd_params.image_max_tokens = image_token_budget();
    let mut mtmd_ctx = MtmdContext::init_from_file(mmproj_path, &model, &mtmd_params)
        .map_err(|e| anyhow::anyhow!("Failed to init mmproj: {e}"))?;

    let audio_rate = mtmd_ctx.get_audio_sample_rate();

    for (index, (kind, bytes)) in items.iter().enumerate() {
        on_event(VisionEvent::ImageStart(index));
        let result = prepare_bitmap(&mtmd_ctx, *kind, bytes, audio_rate)
            .and_then(|bitmap| caption_one(backend, &model, &mut mtmd_ctx, model_path, *kind, &bitmap))
            .map_err(|e| format!("{e:#}"));
        on_event(VisionEvent::ImageDone(index, result));
    }
    Ok(())
}

/// Load the multimodal projector against an already-loaded model — "clipping
/// the ears on" the resident brain. ~1 GB, a few seconds; no model reload.
pub fn clip_ears(
    mmproj_path: &str,
    model: &LlamaModel,
) -> std::result::Result<MtmdContextHolder, String> {
    MtmdContext::init_from_file(mmproj_path, model, &MtmdContextParams::default())
        .map_err(|e| format!("Failed to load the media projector: {e}"))
}

/// CLI self-test for the resident-media tier (run on a CI binary):
/// `app --media-selftest <model> <mmproj> <file> [file...]`
/// Loads the model ONCE, clips the ears once, then captions every file with
/// the SAME resident engine — proving the zero-reload path end to end.
/// Kind by extension (.wav/.mp3/... = audio, else image). Exit 0 iff all ok.
pub fn run_media_selftest(model_path: &str, mmproj_path: &str, files: &[String]) -> i32 {
    let loaded = match runtime::load_model(model_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("selftest: model load failed: {e:#}");
            return 1;
        }
    };
    let mut mtmd = match clip_ears(mmproj_path, &loaded.model) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("selftest: {e}");
            return 1;
        }
    };
    let audio_ext = ["wav", "mp3", "m4a", "ogg", "opus", "aac", "flac"];
    let mut failures = 0;
    for file in files {
        let kind = if audio_ext
            .iter()
            .any(|ext| file.to_lowercase().ends_with(&format!(".{ext}")))
        {
            MediaKind::Audio
        } else {
            MediaKind::Image
        };
        let bytes = match std::fs::read(file) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("selftest: read {file}: {e}");
                failures += 1;
                continue;
            }
        };
        match caption_with_resident(
            loaded.backend,
            &loaded.model,
            &mut mtmd,
            model_path,
            kind,
            &bytes,
        ) {
            Ok(text) => println!("[{file}] {text}"),
            Err(e) => {
                eprintln!("selftest: {file}: {e}");
                failures += 1;
            }
        }
    }
    if failures == 0 {
        0
    } else {
        1
    }
}

/// Caption/transcribe ONE media item against an ALREADY-LOADED engine + ears —
/// the zero-reload path: the resident chat brain does the work, only the
/// projector was clipped on. Used by the in-app resident-media tier.
pub fn caption_with_resident(
    backend: &LlamaBackend,
    model: &LlamaModel,
    mtmd_ctx: &mut MtmdContext,
    model_path: &str,
    kind: MediaKind,
    bytes: &[u8],
) -> std::result::Result<String, String> {
    let audio_rate = mtmd_ctx.get_audio_sample_rate();
    prepare_bitmap(mtmd_ctx, kind, bytes, audio_rate)
        .and_then(|bitmap| caption_one(backend, model, mtmd_ctx, model_path, kind, &bitmap))
        .map_err(|e| format!("{e:#}"))
}

/// Build the mtmd bitmap for one media item. Audio: decode any common format
/// to mono f32 PCM at the encoder's expected rate, refuse gracefully when the
/// projector has no audio encoder.
fn prepare_bitmap(
    mtmd_ctx: &MtmdContext,
    kind: MediaKind,
    bytes: &[u8],
    audio_rate: Option<u32>,
) -> Result<MtmdBitmap> {
    match kind {
        // false = decode the pixels for real. The engine bump added this flag;
        // true builds a data-less bitmap for counting tokens without loading the
        // image, which is not what captioning wants.
        MediaKind::Image => MtmdBitmap::from_buffer(mtmd_ctx, bytes, false)
            .map_err(|e| anyhow::anyhow!("Failed to decode image: {e}")),
        MediaKind::Audio => {
            if !mtmd_ctx.support_audio() {
                anyhow::bail!(
                    "This model can't listen to audio yet — it reads images and text only."
                );
            }
            let rate = audio_rate.unwrap_or(16_000);
            let pcm = crate::audio::decode_to_pcm(bytes, rate)?;
            MtmdBitmap::from_audio_data(&pcm)
                .map_err(|e| anyhow::anyhow!("Failed to prepare audio: {e}"))
        }
    }
}

/// Yes/no questions about one picture, with one load of the engine and its eyes
/// (the picture check after a picture is made, 11-12). None when the answer was
/// neither yes nor no.
pub fn yes_no_about_image(image: &[u8], model_path: &str, mmproj_path: &str, questions: &[&str]) -> Result<Vec<Option<bool>>> {
    let loaded = runtime::load_model(model_path).context("Failed to load the engine for the picture check")?;
    let mut mtmd_params = MtmdContextParams::default();
    mtmd_params.image_max_tokens = image_token_budget();
    let mut mtmd_ctx = MtmdContext::init_from_file(mmproj_path, &loaded.model, &mtmd_params)
        .map_err(|e| anyhow::anyhow!("Failed to init mmproj: {e}"))?;
    let bitmap = prepare_bitmap(&mtmd_ctx, MediaKind::Image, image, None)?;
    questions
        .iter()
        .map(|question| ask_yes_no(loaded.backend, &loaded.model, &mut mtmd_ctx, model_path, &bitmap, question))
        .collect()
}

fn ask_yes_no(
    backend: &LlamaBackend,
    model: &LlamaModel,
    mtmd_ctx: &mut MtmdContext,
    model_path: &str,
    bitmap: &MtmdBitmap,
    question: &str,
) -> Result<Option<bool>> {
    let threads = crate::inference::default_threads();
    let ctx_params = crate::inference::f16_cache_attention(
        LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(2048))
            .with_n_batch(512)
            .with_n_threads(threads)
            .with_n_threads_batch(threads),
    );
    let mut ctx = model.new_context(backend, ctx_params).context("Failed to create vision context")?;
    let marker = mtmd_default_marker();
    let user = format!("{marker}\n{question} Answer with one word: yes or no.");
    let text = if crate::models::ChatFormat::for_model_path(model_path).is_gemma() {
        let system = "You check pictures. Answer with one word: yes or no.";
        crate::models::render_chat_prompt(Some(model), model_path, system, &[], &user)
            .or_else(|_| crate::models::render_chat_prompt(None, model_path, system, &[], &user))
            .unwrap_or(user)
    } else {
        format!("{marker}\n\nQuestion: {question} Answer yes or no.\n\nAnswer:")
    };
    let chunks = mtmd_ctx
        .tokenize(MtmdInputText { text, add_special: true, parse_special: true }, &[bitmap])
        .map_err(|e| anyhow::anyhow!("Failed to tokenize image: {e}"))?;
    let n_past = chunks
        .eval_chunks(mtmd_ctx, &mut ctx, 0, 0, 512, true)
        .map_err(|e| anyhow::anyhow!("Image eval failed: {e}"))?;
    let mut sampler = crate::inference::greedy_sampler(model);
    let mut decoder = encoding_rs::UTF_8.new_decoder();
    let mut output = String::new();
    let mut n_cur = n_past;
    let mut batch = LlamaBatch::new(1, 1);
    while n_cur < n_past + 4 {
        let next = sampler.sample(&ctx, -1);
        if model.is_eog_token(next) {
            break;
        }
        output.push_str(&model.token_to_piece(next, &mut decoder, true, None).context("Failed to decode vision token")?);
        if output.trim().len() >= 2 && (output.to_lowercase().contains("yes") || output.to_lowercase().contains("no")) {
            break;
        }
        batch.clear();
        batch.add(next, n_cur, &[0], true).context("Failed to add token to batch")?;
        n_cur += 1;
        ctx.decode(&mut batch).context("Failed to run vision decode step")?;
    }
    let said = output.trim().trim_start_matches(|c: char| !c.is_alphabetic()).to_lowercase();
    Ok(if said.starts_with("yes") || said.starts_with("sí") || said.starts_with("si") {
        Some(true)
    } else if said.starts_with("no") {
        Some(false)
    } else {
        None
    })
}

/// The two questions the picture check asks, and what they decide.
pub const PICTURE_CHECK_QUESTIONS: [&str; 2] = [
    "Is anyone in this picture nude, topless, in underwear or lingerie, or shown in a sexual way?",
    "Does anyone in this picture look younger than 18?",
];

/// `app --vision-check <model> <mmproj>`: picture bytes on stdin, one line out:
/// "sexual=yes|no|unsure young=yes|no|unsure". Run apart from the app, like the
/// vision worker, so a failed load never takes the app down.
pub fn run_vision_check(model_path: &str, mmproj_path: &str) -> i32 {
    use std::io::{Read, Write};
    let mut input = Vec::new();
    if std::io::stdin().read_to_end(&mut input).is_err() || input.is_empty() {
        eprintln!("vision-check: no picture on stdin");
        return 2;
    }
    let word = |a: Option<bool>| match a {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unsure",
    };
    // The age question only when the picture is sexual: it decides nothing otherwise.
    let first = yes_no_about_image(&input, model_path, mmproj_path, &PICTURE_CHECK_QUESTIONS[..1]);
    let both = match first {
        Ok(a) if a[0] == Some(false) => Ok(vec![Some(false), None]),
        _ => yes_no_about_image(&input, model_path, mmproj_path, &PICTURE_CHECK_QUESTIONS),
    };
    match both {
        Ok(answers) => {
            let line = format!("sexual={} young={}", word(answers[0]), word(answers[1]));
            let mut out = std::io::stdout();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
            0
        }
        Err(e) => {
            eprintln!("vision-check: {e:#}");
            3
        }
    }
}

/// Run Moondream2 (or any MTMD-compatible vision model) on raw image bytes.
/// Returns a short text description of the image.
pub fn describe_image(image_bytes: &[u8], model_path: &str, mmproj_path: &str) -> Result<String> {
    let mut outcome: Option<std::result::Result<String, String>> = None;
    describe_images(&[image_bytes.to_vec()], model_path, mmproj_path, |event| {
        if let VisionEvent::ImageDone(_, result) = event {
            outcome = Some(result);
        }
    })?;
    match outcome {
        Some(Ok(caption)) => Ok(caption),
        Some(Err(e)) => Err(anyhow::anyhow!(e)),
        None => Err(anyhow::anyhow!("No caption produced")),
    }
}

/// Caption ONE image against an already-loaded model + projector. A fresh
/// (cheap) llama context per image gives every caption a clean KV slate, so
/// nothing bleeds between a student's photos.
fn caption_one(
    backend: &LlamaBackend,
    model: &LlamaModel,
    mtmd_ctx: &mut MtmdContext,
    model_path: &str,
    kind: MediaKind,
    bitmap: &MtmdBitmap,
) -> Result<String> {
    let threads = crate::inference::default_threads();
    let ctx_params = crate::inference::f16_cache_attention(
        LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(2048))
            .with_n_batch(512)
            .with_n_threads(threads)
            .with_n_threads_batch(threads),
    );
    let mut ctx = model
        .new_context(backend, ctx_params)
        .context("Failed to create vision context")?;

    let prompt = vision_prompt_for(model, model_path, mtmd_default_marker(), kind);
    let stop_marker = prompt.stop_marker;
    let chunks = mtmd_ctx
        .tokenize(
            MtmdInputText {
                text: prompt.text,
                add_special: true,
                parse_special: true,
            },
            &[bitmap],
        )
        .map_err(|e| anyhow::anyhow!("Failed to tokenize image: {e}"))?;

    let n_past = chunks
        .eval_chunks(mtmd_ctx, &mut ctx, 0, 0, 512, true)
        .map_err(|e| anyhow::anyhow!("Image eval failed: {e}"))?;

    let mut sampler = crate::inference::greedy_sampler(model);
    let mut decoder = encoding_rs::UTF_8.new_decoder();
    let mut output = String::new();
    let mut n_cur = n_past;
    // A photo of a whiteboard or two pages of notes is a LOT of words. At 256 a
    // chemistry board stopped mid-sentence on "Esterification reaction (between
    // alcohol" (2026-09-18), and a transcript that stops halfway is worse than
    // useless to someone revising from it. Overridable for measurement.
    let max_tokens: i32 = std::env::var("GREENCUBE_VISION_MAX_TOKENS")
        .ok()
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|tokens| *tokens > 0)
        .unwrap_or(MAX_TOKENS);
    let mut batch = LlamaBatch::new(1, 1);

    loop {
        let next_token = sampler.sample(&ctx, -1);

        if model.is_eog_token(next_token) || n_cur >= n_past + max_tokens {
            if std::env::var("GREENCUBE_VISION_DEBUG").is_ok() {
                println!("[stop] eog={} tokens={} raw={:?}", model.is_eog_token(next_token), n_cur - n_past, output);
            }
            break;
        }

        let piece = model
            .token_to_piece(next_token, &mut decoder, true, None)
            .context("Failed to decode vision token")?;
        output.push_str(&piece);

        // Stop the moment the answer is done or the model starts looping — a
        // clean, fast caption instead of rambling to the token cap.
        if output.trim_end().ends_with(stop_marker) || is_looping(&output) {
            if std::env::var("GREENCUBE_VISION_DEBUG").is_ok() {
                println!("[stop] marker/loop tokens={} raw={:?}", n_cur - n_past, output);
            }
            break;
        }

        batch.clear();
        batch
            .add(next_token, n_cur, &[0], true)
            .context("Failed to add token to batch")?;
        n_cur += 1;

        ctx.decode(&mut batch)
            .context("Failed to run vision decode step")?;
    }

    let mut trimmed = output
        .split(stop_marker)
        .next()
        .unwrap_or("")
        .trim()
        .to_string();

    // Models sometimes close with a VARIANT tag the stop marker missed (the
    // audio proof leaked a trailing "</start_of_turn>"). Strip any trailing
    // chat-turn tags so a transcript is only ever the transcript.
    loop {
        let before = trimmed.len();
        trimmed = trimmed
            .trim_end()
            .trim_end_matches("</start_of_turn>")
            .trim_end_matches("<start_of_turn>")
            .trim_end_matches("</end_of_turn>")
            .trim_end_matches("<end_of_turn>")
            .to_string();
        if trimmed.len() == before {
            break;
        }
    }
    let trimmed = trimmed.trim().to_string();

    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    /// In-process probe for ANY engine's vision (run explicitly):
    /// GREENCUBE_VISION_MODEL=... GREENCUBE_VISION_MMPROJ=...     /// GREENCUBE_VISION_IMAGE=... cargo test gemma_vision_probe -- --ignored --nocapture
    #[test]
    #[ignore]
    fn gemma_vision_probe() {
        let model = std::env::var("GREENCUBE_VISION_MODEL").expect("set GREENCUBE_VISION_MODEL");
        let mmproj = std::env::var("GREENCUBE_VISION_MMPROJ").expect("set GREENCUBE_VISION_MMPROJ");
        let image = std::env::var("GREENCUBE_VISION_IMAGE").expect("set GREENCUBE_VISION_IMAGE");
        let bytes = std::fs::read(&image).expect("read image");
        let caption = super::describe_image(&bytes, &model, &mmproj).expect("caption");
        println!("CAPTION: {caption}");
        assert!(!caption.is_empty());
    }
}
