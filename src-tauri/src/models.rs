use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelEntry {
    pub id: &'static str,
    /// One plain line shown next to the model in the picker. Written for
    /// someone choosing, not a spec sheet: what it's good at and what it
    /// costs them. Honest about the trade-off — never marketing.
    pub blurb: &'static str,
    pub name: &'static str,
    pub display_name: &'static str,
    pub filename: &'static str,
    pub legacy_filenames: &'static [&'static str],
    pub repo: &'static str,
    pub size_bytes: u64,
    pub min_ram_gb: u64,
    pub min_vram_gb: u64,
    /// The window the model was actually TRAINED for, read from its own GGUF
    /// header — not a number we picked.
    ///
    /// It used to be two facts at once: the model's limit and our safety clamp.
    /// That hid real capability, because the clamp was chosen for laptops and
    /// then applied to every machine. Gemma 4 E4B was declared at 32k and is
    /// trained for 131k; Qwen3.5 9B was declared at 16k and is trained for
    /// 262k. A workstation was being held to a laptop's window for no reason.
    ///
    /// What a machine can AFFORD is decided in two places that know about
    /// memory — recommended_ctx here, and clamp_ctx_to_available_ram at load
    /// time. Both cut this number down; neither can raise it, which is why it
    /// has to be the truth about the model.
    pub context_size: u32,
    pub reasoning_pair_id: Option<&'static str>,
    pub coding_specialist: bool,
    /// The catalog model this one is suggested over for coding agents (OpenCode, Pi, any
    /// agent on the local server): measured against that one, and offered only where agents
    /// would run it. Qwen3.5 4B over Cube 4B: on a failing-test fix with OpenCode and Pi,
    /// 6 tries each, 12 of 12 against 9 of 12; Cube 4B stopped after announcing a step and
    /// repeated tool calls (night of 17-18 Dec, 16 GB laptop). Nothing is suggested over a
    /// model no measurement covered.
    pub agent_coding_over: Option<&'static str>,
    pub vision_captioner: bool,
    /// True when this entry is used for the computer-use agent loop (vision + action JSON).
    /// Excluded from general-purpose and coding model selection paths.
    pub vision_action: bool,
    /// Filename of the multimodal projector stored next to the main GGUF, if required.
    pub mmproj_filename: Option<&'static str>,
}

/// Base URL for the GreenCube model CDN — Cloudflare R2 bucket `greencube-models`
/// exposed via the custom domain models.greencube.app (public read, CDN-cached).
pub const MODEL_CDN_BASE_URL: &str = "https://models.greencube.app";

pub fn expected_mmproj_size(filename: &str) -> u64 {
    match filename {
        "gemma-4-E4B-it-mmproj-F16.gguf" => 990_372_672,
        "gemma-4-E2B-it-mmproj-F16.gguf" => 985_654_080,
        "gemma-4-12B-it-mmproj-F16.gguf" => 175_115_840,
        "gemma-4-26B-A4B-it-mmproj-F16.gguf" => 1_193_058_784,
        "moondream2-mmproj-f16.gguf" => 909_777_984,
        _ => 0,
    }
}

/// Ordered lightest to heaviest. Coding/vision entries excluded from general recommendation.
pub static MODELS: &[ModelEntry] = &[
    ModelEntry {
        id: "phi4-mini",
        blurb: "Small and quick. Fine for everyday questions on a light machine.",
        name: "Phi-4 Mini Instruct (2.4 GB)",
        display_name: "Phi-4 Mini",
        filename: "microsoft_Phi-4-mini-instruct-Q4_K_M.gguf",
        legacy_filenames: &["Phi-4-mini-instruct-Q4_K_M.gguf"],
        repo: "bartowski/microsoft_Phi-4-mini-instruct-GGUF",
        size_bytes: 2_491_874_688,
        min_ram_gb: 0,
        min_vram_gb: 4,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    // Gemma 4 E2B — the challenger for the smallest machines, measured against
    // Phi-4 Mini on an Intel Core Ultra 5 125U (2026-09-20) at almost exactly
    // the same size on disk: 20 seconds to a complete answer against Phi's 28,
    // and 17.9 tokens/sec against 13.8 on the processor. It also has its own
    // eyes, which Phi has not — today the smallest machines get a separate
    // captioner bolted on instead of an engine that can see.
    //
    // Both files were uploaded to the CDN on 2026-09-21 via the
    // upload-model-asset workflow. The projector is RENAMED from the
    // publisher's bare mmproj-F16.gguf — a flat bucket has one namespace and
    // every Gemma ships a projector by that name, so uploading it as-is would
    // have overwritten E4B's.
    ModelEntry {
        id: "gemma4-e2b",
        blurb: "Fast and light on any laptop, and reads your images.",
        name: "Gemma 4 E2B Instruct (2.9 GB)",
        display_name: "Cube 2B",
        filename: "gemma-4-E2B-it-Q4_K_M.gguf",
        legacy_filenames: &["gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf"],
        repo: "unsloth/gemma-4-E2B-it-GGUF",
        size_bytes: 3_106_738_272,
        min_ram_gb: 0,
        min_vram_gb: 4,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: Some("gemma-4-E2B-it-mmproj-F16.gguf"),
    },
    ModelEntry {
        id: "llama3.2-3b",
        blurb: "Fast and light. Simpler answers, and it can't read images.",
        name: "Llama 3.2 3B Instruct (2.0 GB)",
        display_name: "Llama 3.2 3B",
        filename: "Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "bartowski/Llama-3.2-3B-Instruct-GGUF",
        // Exact byte count of the file on our CDN — a rounded guess makes the
        // download progress bar lie and the disk-space check wrong.
        size_bytes: 2_019_377_696,
        min_ram_gb: 0,
        min_vram_gb: 4,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "qwen3.5-4b",
        blurb: "Small all-rounder. Quick replies and decent at maths.",
        name: "Qwen3.5 4B Instruct (2.7 GB)",
        display_name: "Qwen3.5 4B",
        filename: "Qwen3.5-4B-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "unsloth/Qwen3.5-4B-GGUF",
        size_bytes: 2_740_000_000,
        min_ram_gb: 0,
        min_vram_gb: 4,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: Some("gemma4-e4b"),
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "llama3-8b",
        blurb: "Good general knowledge. Wants a bit more memory.",
        name: "Llama 3.1 8B Instruct (4.9 GB)",
        display_name: "Llama 3.1 8B",
        filename: "Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "bartowski/Meta-Llama-3.1-8B-Instruct-GGUF",
        size_bytes: 4_920_739_232,
        min_ram_gb: 0,
        min_vram_gb: 6,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "qwen3.5-9b",
        blurb: "Stronger reasoning and maths. Slower on a laptop.",
        name: "Qwen3.5 9B Instruct (5.7 GB)",
        display_name: "Qwen3.5 9B",
        filename: "Qwen3.5-9B-Q4_K_M.gguf",
        legacy_filenames: &["Qwen_Qwen3.5-9B-Q4_K_M.gguf"],
        repo: "unsloth/Qwen3.5-9B-GGUF",
        size_bytes: 5_680_522_464,
        min_ram_gb: 0,
        min_vram_gb: 8,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    // LFM2.5 (8B-A1B MoE, ~1B active) is the lighter, faster alternative for the
    // most RAM-tight laptops — far lighter to RUN than the 9B-dense Qwen3.5 9B
    // above. It stays 0-min / manually selectable, but it is NO LONGER the auto-
    // default: Gemma 4 E4B (placed right after it, the last 0-min entry) is the
    // chosen laptop default. The recommender picks the LAST 0-min entry that fits.
    ModelEntry {
        id: "lfm2.5-8b-a1b",
        blurb: "Fast for its size and thinks before answering. Good for study help.",
        name: "LFM2.5 8B A1B (5.4 GB)",
        display_name: "LFM2.5 8B",
        filename: "LFM2.5-8B-A1B-UD-Q4_K_XL.gguf",
        legacy_filenames: &[],
        repo: "unsloth/LFM2.5-8B-A1B-GGUF",
        size_bytes: 5_351_583_328,
        min_ram_gb: 0,
        min_vram_gb: 8,
        context_size: 128_000,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    // Gemma 4 E4B — the CHOSEN laptop default (user pick 2026-06-27: trusted
    // Google model, best answer quality of the laptop tier; a bit slower than the
    // LFM MoE but worth it). LAST in the 0-min tier so the recommender selects it
    // for ≈8-21 GB machines. Runs the safe F16 path (arch gemma4, not lfm) at a
    // 2048 window for now — see model_supports_quantized_kv for the Q8_0 fast path.
    ModelEntry {
        id: "gemma4-e4b",
        blurb: "Smarter, and reads your images. Slower to answer.",
        name: "Gemma 4 E4B Instruct (4.2 GB)",
        display_name: "Cube 4B",
        // Verified against the on-disk file in C:\models. "UD-Q4_K_XL" + "qat" is
        // the Unsloth dynamic quant; keep the primary filename matching reality.
        filename: "gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf",
        legacy_filenames: &[
            "google_gemma-4-E4B-it-Q4_K_M.gguf",
            "gemma-4-E4B-it-Q4_K_M.gguf",
        ],
        // The qat dynamic-quant lives in the -qat- repo (verified: the plain
        // -GGUF repo 404s for this exact file). Both the R2 upload and any HF
        // fallback must use this repo.
        repo: "unsloth/gemma-4-E4B-it-qat-GGUF",
        size_bytes: 4_215_693_760,
        min_ram_gb: 0,
        min_vram_gb: 6,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        // Gemma E4B is natively multimodal: this projector (vision + audio
        // encoders, ~990 MB, from the same unsloth repo as the weights) gives
        // the resident engine its own eyes — no separate captioner model
        // needed when it's present. describe_image prefers it automatically.
        // NOTE: upload this exact filename to the R2 CDN for in-app downloads.
        mmproj_filename: Some("gemma-4-E4B-it-mmproj-F16.gguf"),
    },
    // Gemma 4 12B — the step up from E4B for a machine with room, and the
    // bigger of the two engines that can read a photo without a separate
    // captioner. Same QAT dynamic quant as E4B, from the same publisher, so
    // its chat format and its projector behave the same way. Its projector is
    // small (175 MB against E4B's ~990 MB) because the 12B carries more of the
    // work in the model itself.
    //
    // Uploaded to the CDN on 2026-09-18 under these exact filenames; the
    // projector is RENAMED from the publisher's bare mmproj-F16.gguf, which
    // would otherwise collide with every other model's projector in a flat
    // bucket.
    // Gemma 4 12B Compact (UD-IQ3_XXS, 4.32 GB) — verified 6 GB GPU winner (10 Dec 2026):
    // beats Gemma 4 E4B on hard coding & reasoning while leaving ~1.7 GB VRAM headroom
    // on a 6 GB card (e.g. GTX 1660 Super / RTX 3050 / 4050) for long context windows.
    ModelEntry {
        id: "gemma4-12b-compact",
        blurb: "12B brains sized for 6 GB graphics cards, with room left for long chats.",
        name: "Gemma 4 12B Compact (4.3 GB)",
        display_name: "Cube 12B Compact",
        filename: "gemma-4-12b-it-UD-IQ3_XXS.gguf",
        legacy_filenames: &[],
        repo: "unsloth/gemma-4-12b-it-GGUF",
        size_bytes: 4_639_716_160,
        min_ram_gb: 12,
        min_vram_gb: 6,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: Some("gemma-4-12B-it-mmproj-F16.gguf"),
    },
    // Gemma 4 12B (IQ4_XS, 5.94 GB) — verified 8 GB GPU winner (10 Dec 2026):
    // 15/20 Hard Suite with 0 BADs (beat Q4_K_M while leaving 2+ GB VRAM headroom on
    // 8 GB cards like RTX 3060 Ti / 4060 / 5060 / RX 6600 / RX 5700 XT for big context).
    ModelEntry {
        id: "gemma4-12b",
        blurb: "Sharp 12B all-rounder for 8 GB+ graphics cards, with generous context headroom.",
        name: "Gemma 4 12B Instruct (5.9 GB)",
        display_name: "Cube 12B",
        filename: "gemma-4-12b-it-IQ4_XS.gguf",
        legacy_filenames: &[
            "gemma-4-12B-it-qat-UD-Q4_K_XL.gguf",
            "gemma-4-12b-it-Q4_K_M.gguf",
        ],
        repo: "unsloth/gemma-4-12b-it-GGUF",
        size_bytes: 6_375_734_080,
        min_ram_gb: 12,
        min_vram_gb: 8,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: Some("gemma-4-12B-it-mmproj-F16.gguf"),
    },
    ModelEntry {
        id: "qwen3-14b",
        blurb: "Noticeably smarter, noticeably slower. Wants a roomy machine.",
        name: "Qwen3 14B Instruct (9.0 GB)",
        display_name: "Qwen3 14B",
        filename: "Qwen3-14B-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "Qwen/Qwen3-14B-GGUF",
        size_bytes: 9_001_752_960,
        min_ram_gb: 22,
        min_vram_gb: 12,
        context_size: 32_768,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    // Qwen 4 35B-A3B (UD-IQ2_XXS, 11.1 GB active + 10.7 GB SSD Engram) — verified
    // 16 GB GPU / 24 GB Mac powerhouse (10 Dec 2026): 16/20 Hard Suite with 0 BADs,
    // 6/6 hard reasoning, #1 Catalan score, and 68 tok/s while leaving ~5 GB VRAM headroom
    // on a 16 GB card for big context windows.
    ModelEntry {
        id: "qwen4-35b-a3b",
        blurb: "Huge 35B brain built for 16 GB graphics cards. Very strong at logic and reasoning.",
        name: "Qwen 4 35B-A3B MoE (11.1 GB active)",
        display_name: "Qwen 4 35B",
        filename: "Qwen4-35B-A3B-UD-IQ2_XXS-00001-of-00002.gguf",
        legacy_filenames: &[],
        repo: "unsloth/Qwen4-35B-A3B-GGUF",
        size_bytes: 11_876_524_128,
        min_ram_gb: 20,
        min_vram_gb: 16,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    // Inkling 2 Mini 26.4B Looped MoE (UD-Q4_K_M, 15.47 GB) — verified #1 overall
    // blind score across all 16 models tested (11 Dec 2026: 54/60 total, 38/40 Std,
    // 16/20 Hard, 9/10 Catalan, 14/14 Spanish, 6/6 Honesty, only 1 BAD out of 30).
    // Placed before gemma4-26b-moe so 24 GB GPU defaults stay on native-vision Cube 26B
    // while power/Catalan/Spanish users can download Inkling 2 Mini in 1 click.
    ModelEntry {
        id: "inkling2-mini",
        blurb: "Our sharpest thinker, especially strong in Spanish and Catalan. Text only — best on a 20+ GB card.",
        name: "Inkling 2 Mini 26B-A3B Looped MoE (15.5 GB)",
        display_name: "Inkling 2 Mini",
        filename: "Inkling-2-Mini-UD-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "unsloth/Inkling-2-Mini-GGUF",
        size_bytes: 16_610_544_608,
        min_ram_gb: 24,
        min_vram_gb: 20,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    // Gemma 4 26B-A4B MoE (MXFP4_MOE, 15.41 GB) — verified #1 multimodal/coding champion (10 Dec 2026):
    // 17/20 Hard Suite, perfect 8/8 hard coding, 78 tok/s with MTP, and leaves ~8.5 GB
    // VRAM headroom on 24 GB cards (RTX 3090 / 4090 / 5090 / L4) for huge context windows.
    ModelEntry {
        id: "gemma4-26b-moe",
        blurb: "Fast 26B all-rounder for 24 GB graphics cards. Great at coding and reads your images.",
        name: "Gemma 4 26B-A4B MoE Instruct (15.4 GB)",
        display_name: "Cube 26B",
        filename: "gemma-4-26B-A4B-it-MXFP4_MOE.gguf",
        legacy_filenames: &["google_gemma-4-26B-A4B-it-Q4_K_M.gguf"],
        repo: "unsloth/gemma-4-26B-A4B-it-GGUF",
        size_bytes: 16_551_048_928,
        min_ram_gb: 24,
        min_vram_gb: 20,
        context_size: 262_144,
        reasoning_pair_id: Some("gemma4-31b"),
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: Some("gemma-4-26B-A4B-it-mmproj-F16.gguf"),
    },
    ModelEntry {
        id: "gemma4-31b",
        blurb: "Dense 31B flagship. Only comfortable on a 32 GB+ workstation.",
        name: "Gemma 4 31B Instruct (18.3 GB)",
        display_name: "Cube 31B",
        filename: "gemma-4-31B-it-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "unsloth/gemma-4-31B-it-GGUF",
        size_bytes: 18_323_731_456,
        min_ram_gb: 44,
        min_vram_gb: 28,
        context_size: 32_768,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: Some("gemma-4-31B-it-mmproj-F16.gguf"),
    },
    // Mellum 2, JetBrains, Apache-2.0. A coding specialist and nothing else —
    // never offered as the engine for chat, because the lesson we keep
    // relearning is that a model which wins at one job can still lose as the
    // everyday one (LFM 2.6, 2026).
    //
    // Measured on the laptop against the engine we ship (2026-09-21, see
    // docs/MEASUREMENTS.md): given one function to write from a plain-English
    // spec, Mellum answered correctly and completely in 69 seconds at 6.6
    // tokens/sec, while Gemma 4 E4B spent its budget planning and was cut off
    // mid-function at 94 seconds and 5.1 tokens/sec. A 12B with 2.5B active
    // beat our own engine on its own ground AND ran faster on a processor.
    //
    // It also replaces a coding entry nobody could use: Qwen2.5-Coder 32B below
    // wants 40 GB of RAM, so essentially no customer has ever run it. This one
    // fits an 8 GB graphics card.
    ModelEntry {
        id: "mellum2-12b",
        blurb: "Writes code. Built for it, and light enough to actually run.",
        name: "Mellum 2 12B-A2.5B Instruct (7.5 GB)",
        display_name: "Mellum 2",
        filename: "Mellum2-12B-A2.5B-Instruct-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "JetBrains/Mellum2-12B-A2.5B-Instruct-GGUF-Q4_K_M",
        size_bytes: 8_071_293_600,
        min_ram_gb: 12,
        min_vram_gb: 10,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: true,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "qwen25-coder-32b",
        blurb: "Specialist for writing code. Very large.",
        name: "Qwen2.5-Coder 32B Instruct (19.8 GB)",
        display_name: "Qwen2.5-Coder 32B",
        filename: "Qwen2.5-Coder-32B-Instruct-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "bartowski/Qwen2.5-Coder-32B-Instruct-GGUF",
        size_bytes: 19_851_336_672,
        min_ram_gb: 40,
        min_vram_gb: 24,
        context_size: 32_768,
        reasoning_pair_id: None,
        coding_specialist: true,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "moondream2",
        blurb: "Reads images only. Used behind the scenes, not for chat.",
        name: "Moondream 2 Vision (2.8 GB)",
        display_name: "Moondream 2",
        filename: "moondream2-text-model-f16.gguf",
        legacy_filenames: &[],
        repo: "moondream/moondream2-gguf",
        size_bytes: 2_839_534_976,
        min_ram_gb: 0,
        min_vram_gb: 2,
        context_size: 2_048,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: true,
        vision_action: false,
        mmproj_filename: Some("moondream2-mmproj-f16.gguf"),
    },
    // Vision-action models for the computer-use agent loop.
    // Filenames MUST byte-for-byte match the HF repo — bartowski's Qwen2.5-VL
    // repos uniquely use a `Qwen_` prefix on both repo name and files.
    // Do not "normalize" these.
    ModelEntry {
        id: "qwen25-vl-3b-action",
        blurb: "Reads the screen for computer use. Not a chat model.",
        name: "Qwen2.5-VL 3B Computer Use (1.9 GB)",
        display_name: "Qwen2.5-VL 3B",
        filename: "Qwen_Qwen2.5-VL-3B-Instruct-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "bartowski/Qwen_Qwen2.5-VL-3B-Instruct-GGUF",
        size_bytes: 1_900_000_000,
        min_ram_gb: 0,
        min_vram_gb: 4,
        context_size: 8_192,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: true,
        mmproj_filename: Some("mmproj-Qwen_Qwen2.5-VL-3B-Instruct-f16.gguf"),
    },
    ModelEntry {
        id: "qwen25-vl-7b-action",
        blurb: "Reads the screen for computer use. Not a chat model.",
        name: "Qwen2.5-VL 7B Computer Use (4.4 GB)",
        display_name: "Qwen2.5-VL 7B",
        filename: "Qwen_Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "bartowski/Qwen_Qwen2.5-VL-7B-Instruct-GGUF",
        size_bytes: 4_400_000_000,
        min_ram_gb: 0,
        min_vram_gb: 8,
        context_size: 8_192,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: true,
        mmproj_filename: Some("mmproj-Qwen_Qwen2.5-VL-7B-Instruct-f16.gguf"),
    },
    // Popular models people can try (22 Dec 2026). See `only_to_try`: kept at the end, so
    // everything that searches the catalog in order meets the measured engines first.
    ModelEntry {
        id: "minicpm5-2b",
        blurb: "The smallest here. For very light PCs and quick questions.",
        name: "MiniCPM5 2B (1.6 GB)",
        display_name: "MiniCPM5 2B",
        filename: "MiniCPM5-2B-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "openbmb/MiniCPM5-2B-GGUF",
        size_bytes: 1_561_318_368,
        min_ram_gb: 0,
        min_vram_gb: 4,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "ornith1.5-9b",
        blurb: "A popular 9B all-rounder. Slower on a laptop.",
        name: "Ornith 1.5 9B (5.8 GB)",
        display_name: "Ornith 1.5 9B",
        filename: "Ornith-1.5-9B-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "ornith-ai/Ornith-1.5-9B-GGUF",
        size_bytes: 5_780_090_816,
        min_ram_gb: 0,
        min_vram_gb: 8,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "qwen3.8-27b",
        blurb: "One of the most downloaded models. Best on a 24 GB graphics card, slow without one.",
        name: "Qwen3.8 27B (16.6 GB)",
        display_name: "Qwen3.8 27B",
        filename: "Qwen3.8-27B-UD-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "unsloth/Qwen3.8-27B-GGUF",
        size_bytes: 16_564_259_744,
        min_ram_gb: 26,
        min_vram_gb: 20,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "qwen3.6-35b-a3b",
        blurb: "A big model that stays quick, because it only uses a small part of itself for each word.",
        name: "Qwen3.6 35B-A3B MoE (17.7 GB)",
        display_name: "Qwen3.6 35B",
        filename: "Qwen3.6-35B-A3B-UD-IQ4_XS.gguf",
        legacy_filenames: &[],
        repo: "unsloth/Qwen3.6-35B-A3B-GGUF",
        size_bytes: 17_730_509_792,
        min_ram_gb: 26,
        min_vram_gb: 20,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "qwen3-coder-30b-a3b",
        blurb: "A popular model for writing code. Needs a big graphics card or plenty of memory.",
        name: "Qwen3-Coder 30B-A3B MoE Instruct (17.7 GB)",
        display_name: "Qwen3-Coder 30B",
        filename: "Qwen3-Coder-30B-A3B-Instruct-UD-Q4_K_XL.gguf",
        legacy_filenames: &[],
        repo: "unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF",
        size_bytes: 17_665_334_432,
        min_ram_gb: 26,
        min_vram_gb: 20,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: true,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "gpt-oss-20b",
        blurb: "OpenAI's open model. It always thinks a little before it answers.",
        name: "gpt-oss 20B MoE (12.1 GB)",
        display_name: "gpt-oss 20B",
        filename: "gpt-oss-20b-MXFP4.gguf",
        legacy_filenames: &[],
        repo: "ggml-org/gpt-oss-20b-GGUF",
        size_bytes: 12_109_566_624,
        min_ram_gb: 20,
        min_vram_gb: 16,
        context_size: 131_072,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "ornith1.5-35b-a3b",
        blurb: "The big Ornith. For PCs with a 24 GB graphics card or lots of memory.",
        name: "Ornith 1.5 35B-A3B MoE (21.7 GB)",
        display_name: "Ornith 1.5 35B",
        filename: "Ornith-1.5-35B-Q4_K_M.gguf",
        legacy_filenames: &[],
        repo: "ornith-ai/Ornith-1.5-35B-A3B-GGUF",
        size_bytes: 21_713_463_040,
        min_ram_gb: 34,
        min_vram_gb: 24,
        context_size: 262_144,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    // Muse Glimmer 1.5 30B, Meta, Apache-2.0 (26 Dec 2026). Text only here so far: its picture file (2 GB) is not
    // wired up. The smaller file is the ISTA lab's 3-bit one: its word table, 2.7 GB of it, stays in system memory.
    ModelEntry {
        id: "muse-glimmer-1.5-30b-compact",
        blurb: "Meta's 30B in a smaller file. Strong at coding, for 16 GB graphics cards.",
        name: "Muse Glimmer 1.5 30B Compact (12.6 GB)",
        display_name: "Muse Glimmer 30B Compact",
        filename: "Muse-Glimmer-1.5-30B-GSQ-RCO-IQ3_XXS.gguf",
        legacy_filenames: &[],
        repo: "ISTA-DASLab/Muse-Glimmer-1.5-30B-GSQ-RCO-GGUF",
        size_bytes: 12_627_774_976,
        min_ram_gb: 20,
        min_vram_gb: 16,
        context_size: 1_048_576,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
    ModelEntry {
        id: "muse-glimmer-1.5-30b",
        blurb: "Meta's 30B. Strong at coding, for 24 GB graphics cards.",
        name: "Muse Glimmer 1.5 30B (15.7 GB)",
        display_name: "Muse Glimmer 30B",
        filename: "Muse-Glimmer-1.5-30B-UD-Q4_K_XL.gguf",
        legacy_filenames: &[],
        repo: "unsloth/Muse-Glimmer-1.5-30B-GGUF",
        size_bytes: 15_686_273_120,
        min_ram_gb: 24,
        min_vram_gb: 20,
        context_size: 1_048_576,
        reasoning_pair_id: None,
        coding_specialist: false,
        agent_coding_over: None,
        vision_captioner: false,
        vision_action: false,
        mmproj_filename: None,
    },
];

/// Platform-aware models directory.
pub fn models_dir() -> PathBuf {
    if cfg!(target_os = "windows") {
        PathBuf::from("C:\\models")
    } else if cfg!(target_os = "macos") {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".greencube").join("models")
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("greencube")
            .join("models")
    }
}

/// RAM actually usable for model loading after OS + app overhead.
pub fn usable_ram_gb(total_ram_gb: u64) -> u64 {
    let reserve = if total_ram_gb >= 32 {
        (total_ram_gb as f64 * 0.15).ceil() as u64
    } else {
        4
    };
    total_ram_gb.saturating_sub(reserve)
}

pub fn download_url(model: &ModelEntry) -> String {
    format!("{}/{}", MODEL_CDN_BASE_URL, model.filename)
}

/// Public, ungated Hugging Face mirror URL (no account or token required) used as
/// an automatic silent fallback when a newly-added model file is not yet mirrored
/// on `models.greencube.app`.
pub fn hf_fallback_url(model: &ModelEntry) -> String {
    let remote_path = match model.id {
        "qwen4-35b-a3b" => "UD-IQ2_XXS/Qwen4-35B-A3B-UD-IQ2_XXS-00001-of-00002.gguf",
        _ => model.filename,
    };
    format!("https://huggingface.co/{}/resolve/main/{}", model.repo, remote_path)
}

/// Extra split shards (local filename, HF subpath, exact byte size) for multi-part GGUFs.
pub fn extra_split_parts(model: &ModelEntry) -> &'static [(&'static str, &'static str, u64)] {
    match model.id {
        "qwen4-35b-a3b" => &[(
            "Qwen4-35B-A3B-UD-IQ2_XXS-00002-of-00002.gguf",
            "UD-IQ2_XXS/Qwen4-35B-A3B-UD-IQ2_XXS-00002-of-00002.gguf",
            11_520_258_240,
        )],
        _ => &[],
    }
}

/// What happens once `new` is ready to replace `old`: (use the new one, delete the old one).
/// A model `picked` during the download is the newer wish, so it stays, and its file with it.
pub fn after_replacing(picked: Option<&str>, old: Option<&str>, new: &str) -> (bool, bool) {
    match picked {
        Some(id) if id != new => (false, Some(id) != old),
        _ => (true, true),
    }
}

/// The picture file that goes away with `old` when `new` replaces it: none if `new` or
/// another installed model reads pictures with the same file.
pub fn mmproj_only_for(
    old: &ModelEntry,
    new: &ModelEntry,
    is_installed: impl Fn(&ModelEntry) -> bool,
) -> Option<&'static str> {
    let file = old.mmproj_filename?;
    let still_needed = new.mmproj_filename == Some(file)
        || MODELS
            .iter()
            .any(|m| m.id != old.id && m.mmproj_filename == Some(file) && is_installed(m));
    (!still_needed).then_some(file)
}

/// Companion MTP speculative decoding helper (local filename, public ungated HF URL, exact bytes).
/// Auto-downloaded silently alongside Gemma 4 models (R2 CDN first, then public HF fallback)
/// for +34% to +68% faster writing speed with zero quality loss.
pub fn mtp_companion_asset(model_id: &str) -> Option<(&'static str, &'static str, u64)> {
    match model_id {
        "gemma4-e2b" => Some((
            "mtp-gemma-4-E2B-it-Q8_0.gguf",
            "https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/MTP/mtp-gemma-4-E2B-it-Q8_0.gguf",
            97_817_664,
        )),
        "gemma4-e4b" => Some((
            "mtp-gemma-4-E4B-it-Q8_0.gguf",
            "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/main/MTP/mtp-gemma-4-E4B-it-Q8_0.gguf",
            98_653_248,
        )),
        "gemma4-12b-compact" | "gemma4-12b" => Some((
            "mtp-gemma-4-12b-it-Q8_0.gguf",
            "https://huggingface.co/unsloth/gemma-4-12b-it-GGUF/resolve/main/MTP/mtp-gemma-4-12b-it-Q8_0.gguf",
            465_109_248,
        )),
        "gemma4-26b-moe" => Some((
            "mtp-gemma-4-26B-A4B-it-Q8_0.gguf",
            "https://huggingface.co/unsloth/gemma-4-26B-A4B-it-GGUF/resolve/main/MTP/mtp-gemma-4-26B-A4B-it-Q8_0.gguf",
            461_766_816,
        )),
        _ => None,
    }
}

/// Mixture-of-experts engines: most of the weights are asleep for any given
/// word. A 26B-A4B wakes about 4B of itself per token, which is why the fit can
/// keep its expert tensors in system memory and still be quick — the part left
/// in RAM is the part rarely touched.
///
/// Kept as a function over ids rather than a field so that adding a model does
/// not mean editing fifteen struct literals; the test below fails if a new id
/// looks like an MoE and is not listed.
pub fn is_mixture_of_experts(model: &ModelEntry) -> bool {
    matches!(
        model.id,
        "gemma4-26b-moe" | "inkling2-mini" | "qwen4-35b-a3b" | "lfm2.5-8b-a1b" | "mellum2-12b"
            | "qwen3.6-35b-a3b" | "qwen3-coder-30b-a3b" | "gpt-oss-20b"
            | "ornith1.5-35b-a3b"
    )
}

/// In the catalog because many people want to try it, not because we measured it: checked to
/// load and answer, never suggested by the recommender. Measure one before taking it off this list.
pub fn only_to_try(model: &ModelEntry) -> bool {
    matches!(
        model.id,
        "minicpm5-2b"
            | "ornith1.5-9b"
            | "qwen3.8-27b"
            | "qwen3.6-35b-a3b"
            | "qwen3-coder-30b-a3b"
            | "gpt-oss-20b"
            | "ornith1.5-35b-a3b"
            | "muse-glimmer-1.5-30b-compact"
            | "muse-glimmer-1.5-30b"
    )
}

/// Can this machine run this engine at all — not "comfortably", not "quickly".
///
/// Until 2026-09-21 the answer was RAM alone, because the loader was
/// all-or-nothing: the card either held the whole model or did nothing, so
/// system memory had to cover the lot. Now the fit puts as many layers on the
/// card as hold and the rest in RAM, so the two pools genuinely add up, and a
/// 32 GB machine with a 12 GB card can run an engine we used to file under
/// "needs a stronger computer".
///
/// The working set is what sits beside the weights — the conversation's memory
/// and the compute buffers. 2 GB is the floor that a small engine needs and
/// grows with the model, the same shape as the old VRAM headroom rule.
pub fn machine_can_run(model: &ModelEntry, total_ram_gb: u64, gpu_vram_gb: u64) -> bool {
    let model_gb = model.size_bytes.div_ceil(1024 * 1024 * 1024);
    // A third of the model, not a quarter. At a quarter the arithmetic let a 16
    // GB machine with an 8 GB card "run" a 16 GiB engine by exactly one
    // gigabyte: a pass on paper, and in life a machine that swaps until it is
    // switched off. The gap between "the numbers add up" and "this is usable"
    // is where a terrible first impression lives, and withholding an engine
    // costs less than handing someone a frozen laptop.
    let working_set_gb = (model_gb / 3).max(2);
    // usable_ram_gb already holds back what the operating system needs.
    usable_ram_gb(total_ram_gb) + gpu_vram_gb >= model_gb + working_set_gb
}

/// True when this engine will NOT fit on the card alone, so some of it runs on
/// the processor. Runnable, and slower than one that fits — the picker says so
/// rather than pretending the two are the same.
pub fn runs_partly_on_processor(model: &ModelEntry, gpu_vram_gb: u64) -> bool {
    gpu_vram_gb > 0 && gpu_vram_gb < model.min_vram_gb
}

pub fn mmproj_download_url(filename: &str) -> String {
    format!("{}/{}", MODEL_CDN_BASE_URL, filename)
}

/// This model should be able to see, and cannot: it declares a projector and
/// there is no usable projector file on disk. A file far below the expected
/// size is a half-finished download, which is missing for our purposes.
pub fn mmproj_missing(model: &ModelEntry) -> bool {
    let Some(filename) = model.mmproj_filename else {
        return false;
    };
    let path = models_dir().join(filename);
    let Ok(metadata) = std::fs::metadata(&path) else {
        return true;
    };
    let expected = expected_mmproj_size(filename);
    expected > 0 && metadata.len() < expected / 2
}

/// Context window sized to fit in available RAM after the model is loaded.
pub fn recommended_ctx(model: &ModelEntry, available_ram_gb: u64) -> u32 {
    window_for_memory(model.size_bytes, available_ram_gb).min(model.context_size)
}

/// The window memory affords an engine of this size: the RAM part of `recommended_ctx`,
/// for engines the catalog does not know too (they were all held to 4,096).
pub fn window_for_memory(size_bytes: u64, available_ram_gb: u64) -> u32 {
    let model_gb = (size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    let free_for_kv = (available_ram_gb as f64) - model_gb - 1.0;

    // Ceilings assume a Q8_0 KV cache (see inference::build_ctx_params), which is
    // ~half the size of F16 — so the same free RAM holds roughly twice the
    // context. Keep these in step with `inference::clamp_ctx_to_available_ram`.
    let max_from_ram = if free_for_kv <= 0.5 {
        4_096
    } else if free_for_kv <= 1.5 {
        8_192
    } else if free_for_kv <= 3.0 {
        16_384
    } else if free_for_kv <= 6.0 {
        32_768
    } else if free_for_kv <= 12.0 {
        65_536
    } else if free_for_kv <= 24.0 {
        131_072
    } else {
        // Thrive, and the reason it needs no tier above it. A workstation with
        // tens of gigabytes free should not be held to a ceiling chosen for
        // laptops; past here the only limits left are the model's own trained
        // context and the memory to hold the cache.
        u32::MAX
    };

    max_from_ram
}

/// The open model a Cube engine is built on (Hector, 2026-11-11: GreenCube's
/// engines are named Cube 2B / 4B / 12B (Bloc, then Lumen the same day: Lumen clashed with an AI trademark filing), always said to be based on Google's
/// Gemma; never claimed as trained by us).
pub fn built_on(model_id: &str) -> Option<&'static str> {
    Some(match model_id {
        "gemma4-e2b" => "Google's Gemma 4 E2B",
        "gemma4-e4b" => "Google's Gemma 4 E4B",
        "gemma4-12b-compact" | "gemma4-12b" => "Google's Gemma 4 12B",
        "gemma4-26b-moe" => "Google's Gemma 4 26B",
        "gemma4-31b" => "Google's Gemma 4 31B",
        "qwen4-35b-a3b" => "Alibaba's Qwen 4 35B-A3B",
        _ => return None,
    })
}

/// Whether this engine thinks by itself before a maths or logic answer (Reasoning mode always does).
/// Measured per engine on unseen maths, 14 Dec 2026, only the switch changing: E2B got 28 of 36 right
/// thinking and 21 without; E4B 9 of 20 and 10, with more than twice the wait and 8 answers cut off at the
/// length limit. An engine nobody has measured thinks.
pub fn thinks_by_itself(model_path: &str) -> bool {
    let filename = Path::new(model_path).file_name().and_then(|name| name.to_str()).unwrap_or("");
    !lookup_by_filename(filename).is_some_and(|model| model.id == "gemma4-e4b")
}

pub fn lookup_by_filename(filename: &str) -> Option<&'static ModelEntry> {
    MODELS.iter().find(|m| {
        m.filename == filename || m.legacy_filenames.iter().any(|legacy| *legacy == filename)
    })
}

/// Fallback prompt-turn syntax used when a loaded model's embedded GGUF chat
/// template is unavailable. The live chat path prefers the embedded template;
/// these explicit adapters keep pre-load classifiers and continuation paths
/// correct instead of pretending every non-Gemma model is ChatML.
///
/// This exists because the gemma-vs-ChatML decision was copied into SEVEN places
/// (chat, continuation, web-page continuation, study intake, search-query gen,
/// vision, plus a dead duplicate), each doing its own `model_path.contains("gemma")`.
/// Add or rename an engine and you had to find all seven; miss one and only that
/// one feature would silently build a malformed prompt and produce garbage. The
/// decision lives here now — the call sites keep their own prompt bodies (the
/// tokens legitimately differ per feature) but ask ONE function what family they're
/// talking to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatFormat {
    Gemma4,
    Llama3,
    Phi4,
    ChatMl,
    Muse,
}

impl ChatFormat {
    /// Filename-based, because that is the only signal every call site has in hand
    /// (they hold a path, not the loaded model). Kept deliberately separate from
    /// inference::model_supports_quantized_kv, which reads the GGUF architecture for
    /// a different decision (KV-cache safety) where the loaded model is available.
    pub fn for_model_path(model_path: &str) -> Self {
        let lower = model_path.to_ascii_lowercase();
        if lower.contains("gemma-4") || lower.contains("gemma4") {
            ChatFormat::Gemma4
        } else if lower.contains("llama-3")
            || lower.contains("llama3")
            || lower.contains("meta-llama")
        {
            ChatFormat::Llama3
        } else if lower.contains("phi-4") || lower.contains("phi4") {
            ChatFormat::Phi4
        } else if lower.contains("muse-glimmer") || lower.contains("muse_glimmer") {
            ChatFormat::Muse
        } else {
            ChatFormat::ChatMl
        }
    }

    pub fn is_gemma(self) -> bool {
        self == ChatFormat::Gemma4
    }

    pub fn is_chatml(self) -> bool {
        self == ChatFormat::ChatMl
    }
}

/// Muse Glimmer addresses every message it writes: `to=self` is its thinking, `to=user` the answer. Its template leaves
/// the turn open before the address, so the engine chooses.
const MUSE_TURN_OPEN: &str = "<|start|>assistant";
const MUSE_TO_USER: &str = " to=user<|message|>";

/// What to add to a prompt so the engine answers the person right away, for a template that leaves the address of the
/// next message to the engine (see `MUSE_TURN_OPEN`). Empty for every other template, and for a prompt already inside
/// a message.
pub fn answer_address(model: Option<&LlamaModel>, model_path: &str, prompt: &str) -> &'static str {
    if !prompt.ends_with(MUSE_TURN_OPEN) {
        return "";
    }
    let addressed = match model.and_then(|model| model.chat_template(None).ok()).and_then(|template| template.to_string().ok()) {
        Some(template) => template.contains("assistant to=self"),
        None => ChatFormat::for_model_path(model_path) == ChatFormat::Muse,
    };
    if addressed { MUSE_TO_USER } else { "" }
}

fn fallback_turn(format: ChatFormat, role: &str, content: &str) -> String {
    match format {
        ChatFormat::Gemma4 => {
            let role = if role == "assistant" { "model" } else { role };
            format!("<|turn>{role}\n{content}<turn|>\n")
        }
        ChatFormat::Llama3 => {
            format!("<|start_header_id|>{role}<|end_header_id|>\n\n{content}<|eot_id|>")
        }
        ChatFormat::Phi4 => format!("<|{role}|>\n{content}<|end|>\n"),
        ChatFormat::ChatMl => format!("<|im_start|>{role}\n{content}<|im_end|>\n"),
        ChatFormat::Muse if role == "assistant" => format!("{MUSE_TURN_OPEN}{MUSE_TO_USER}{content}<|eot|>"),
        ChatFormat::Muse => format!("<|start|>{role}<|message|>{content}<|eot|>"),
    }
}

fn fallback_assistant_open(format: ChatFormat) -> &'static str {
    match format {
        ChatFormat::Gemma4 => "<|turn>model\n",
        ChatFormat::Llama3 => "<|start_header_id|>assistant<|end_header_id|>\n\n",
        ChatFormat::Phi4 => "<|assistant|>\n",
        ChatFormat::ChatMl => "<|im_start|>assistant\n",
        ChatFormat::Muse => MUSE_TURN_OPEN,
    }
}

/// How much an engine with thinking levels thinks when a chat message asks it to, for templates that read
/// `reasoning_effort`. GREENCUBE_REASONING_EFFORT: another level, for measuring.
fn chat_reasoning_effort() -> String {
    std::env::var("GREENCUBE_REASONING_EFFORT").ok().filter(|level| !level.trim().is_empty()).unwrap_or_else(|| "medium".to_string())
}

/// The prompt as the model's own Jinja template writes it, through llama.cpp's full template engine (the one the local
/// server uses). `apply_chat_template` below is the short way: it knows a fixed list of formats and refuses the rest.
fn render_with_jinja(
    model: &LlamaModel,
    model_path: &str,
    system: &str,
    history: &[(String, String)],
    user: &str,
) -> Result<String, String> {
    use llama_cpp_2::chat_oai::{ChatTemplates, OaiChat};
    // Read once per loaded model: a prompt is rendered several times while it is fitted to the window.
    static TEMPLATES: Mutex<Option<(String, usize, ChatTemplates)>> = Mutex::new(None);
    let mut messages = vec![serde_json::json!({ "role": "system", "content": system })];
    messages.extend(history.iter().map(|(role, content)| serde_json::json!({ "role": role, "content": content })));
    messages.push(serde_json::json!({ "role": "user", "content": user }));
    // Thinking off, for templates with that switch: they would open a thought here that nobody asked for.
    let mut request = serde_json::json!({ "messages": messages, "enable_thinking": false, "reasoning_effort": chat_reasoning_effort() });

    let mut templates = TEMPLATES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let key = model.identity_key();
    if !templates.as_ref().is_some_and(|(path, loaded, _)| path == model_path && *loaded == key) {
        *templates = Some((model_path.to_string(), key, ChatTemplates::new(model)?));
    }
    let (_, _, read) = templates.as_ref().ok_or("no chat template")?;
    let (_, rendered) = OaiChat::new(read, model, &request.to_string()).or_else(|_| {
        // A template may refuse a level it does not have.
        request.as_object_mut().map(|fields| fields.remove("reasoning_effort"));
        OaiChat::new(read, model, &request.to_string())
    })?;
    serde_json::from_str::<serde_json::Value>(&rendered)
        .ok()
        .and_then(|info| info.get("prompt").and_then(|prompt| prompt.as_str()).map(str::to_string))
        .filter(|prompt| !prompt.is_empty())
        .ok_or_else(|| "the template wrote no prompt".to_string())
}

/// Render a normal system/history/user prompt. Prefer the GGUF's embedded
/// template whenever the loaded model is available; the model publisher's
/// template is the authoritative source and survives future catalog changes.
pub fn render_chat_prompt(
    model: Option<&LlamaModel>,
    model_path: &str,
    system: &str,
    history: &[(String, String)],
    user: &str,
) -> Result<String, String> {
    if let Some(model) = model {
        let template = model
            .chat_template(None)
            .map_err(|error| format!("Model has no usable embedded chat template: {error}"))?;
        let mut messages = Vec::with_capacity(history.len() + 2);
        messages.push(
            LlamaChatMessage::new("system".to_string(), system.to_string())
                .map_err(|error| format!("Invalid system message: {error}"))?,
        );
        for (role, content) in history {
            messages.push(
                LlamaChatMessage::new(role.clone(), content.clone())
                    .map_err(|error| format!("Invalid {role} message: {error}"))?,
            );
        }
        messages.push(
            LlamaChatMessage::new("user".to_string(), user.to_string())
                .map_err(|error| format!("Invalid user message: {error}"))?,
        );
        let rendered = match model.apply_chat_template(&template, &messages, true) {
            Ok(rendered) => rendered,
            // Gemma 4 keeps the adapter it was measured with (the caller falls back to it). For every other format the
            // short way does not know, the ChatML adapter would be the wrong language: the model's own template is.
            Err(error) if ChatFormat::for_model_path(model_path).is_gemma() => {
                return Err(format!("Could not apply embedded chat template: {error}"));
            }
            Err(_) => render_with_jinja(model, model_path, system, history, user)
                .map_err(|error| format!("Could not apply embedded chat template: {error}"))?,
        };
        // GreenCube's inference entry points add BOS while tokenizing. Publisher
        // Jinja templates commonly render it themselves, so strip only a known
        // leading textual BOS marker to avoid double-BOS tokenization.
        let rendered = ["<|begin_of_text|>", "<bos>", "<s>"]
            .into_iter()
            .find_map(|prefix| rendered.strip_prefix(prefix))
            .unwrap_or(&rendered)
            .to_string();
        return Ok(rendered);
    }

    let format = ChatFormat::for_model_path(model_path);
    let mut prompt = fallback_turn(format, "system", system);
    for (role, content) in history {
        // A system entry in the history is GreenCube's own instruction for this
        // turn and must stay a system turn. Folding it into "user", as this used
        // to do for every non-assistant role, makes the model read the app's
        // instructions as something the person said and answer them.
        let role = match role.as_str() {
            "assistant" => "assistant",
            "system" => "system",
            _ => "user",
        };
        prompt.push_str(&fallback_turn(format, role, content));
    }
    prompt.push_str(&fallback_turn(format, "user", user));
    prompt.push_str(fallback_assistant_open(format));
    Ok(prompt)
}

/// Continuation prompts resume inside an already-open assistant turn, so they
/// cannot use the normal add-generation-prompt API. Keep the family-specific
/// assistant opening tokens centralized here.
pub fn render_continuation_prompt(
    model_path: &str,
    system: &str,
    user: &str,
    assistant_tail: &str,
) -> String {
    let format = ChatFormat::for_model_path(model_path);
    let mut prompt = fallback_turn(format, "system", system);
    prompt.push_str(&fallback_turn(format, "user", user));
    prompt.push_str(fallback_assistant_open(format));
    let address = answer_address(None, model_path, &prompt);
    prompt.push_str(address);
    prompt.push_str(assistant_tail);
    prompt
}

// ── Engine tiers by memory (product decision 2026-08-09) ────────────────────
//
//   up to 14 GB    Phi-4 Mini, automatically (Llama 3.2 3B until 2026-09-10).
//                  Gemma is ~4 GB of weights plus a context; on 8 GB it does not
//                  fit beside the OS at all, and even at 12 the machine spends
//                  its time paging rather than thinking. Offering a choice here
//                  would be offering a bad one.
//   15 GB and up   The user decides, and can have BOTH. Once there is room to
//                  run either properly, which one you want is a question about
//                  you, not about the machine: quick and light, or the bigger
//                  model. A roomy desktop is not exempt from that — plenty of
//                  people with 32 GB would still rather have shorter, sooner replies.
//
// Decided from SPECS, never from a speed test. One timing sample on a machine
// that happened to be busy is a bad reason to change someone's engine, and
// "your computer is slow, here is a worse model" reads as an apology for the
// product. When it is genuinely unusable, the refund door is the honest answer.
pub const SMALL_RAM_TIER_MAX_GB: u64 = 14;

/// The engine for machines too small for the full one, and the "Quick" choice in
/// setup. Setup reads both ids from the hardware profile instead of naming models
/// itself: it used to hardcode them, and opened every machine on the full engine
/// even where this recommender had ruled it out.
///
/// Phi-4 Mini from 2026-09-10, replacing Llama 3.2 3B: on the same study prompts
/// Llama broke 3 of 4 replies (loops, one of them 264 empty table rows) and Phi 1
/// of 5. Phi is not faster than Gemma per token; it starts sooner, writes less and
/// needs a 2.5 GB file instead of 4.2 GB, which is what a small machine needs.
///
/// Gemma 4 E2B since 2026-09-21, replacing Phi-4 Mini. Measured on an Intel Core
/// Ultra 5 125U, both on the processor, same questions:
///   * 20 seconds to a complete answer against Phi's 28;
///   * 17.9 tokens/sec against 13.8, and it reads a pasted page three times faster;
///   * five factual questions (arithmetic, unit conversion, dates, science) with
///     no wrong answers from either, but E2B volunteered a second method for the
///     percentage and wrote three DISTINCT exam questions where Phi repeated one;
///   * 2.6 GB against 2.5 GB — the same machines can hold it.
/// And it has its own eyes. Phi has none, so the smallest machines were the only
/// ones needing a separate captioner downloaded beside the engine to read an
/// image at all.
///
/// Its one measured weakness is counting: twice it announced a number of items
/// and then listed a different number. The system prompt now tells it to count
/// before it writes the number (build_chat_system_block).
pub const FAST_ENGINE_ID: &str = "gemma4-e2b";
/// The automatic engine for everyone it fits, and setup's "All-rounder".
pub const FULL_ENGINE_ID: &str = "gemma4-e4b";

/// True when this machine sits in the band where both engines are reasonable
/// and the choice belongs to the user.
pub fn machine_should_choose_engine(total_ram_gb: u64, gpu_vram_gb: u64) -> bool {
    let gemma_min_vram = MODELS
        .iter()
        .find(|m| m.id == FULL_ENGINE_ID)
        .map(|m| m.min_vram_gb)
        .unwrap_or(6);
    // No upper bound: having room for both is a reason to OFFER both, not a
    // reason to decide for someone.
    total_ram_gb > SMALL_RAM_TIER_MAX_GB && gpu_vram_gb < gemma_min_vram
}

/// Whether the production CDN actually serves this model.
///
/// The catalog entries stay, because someone may already have the GGUF on disk
/// and it must keep working — but we must never OFFER a download that is
/// guaranteed to 404. All four below were verified missing from
/// models.greencube.app; keep this list in step with what is really uploaded.
pub fn model_available_on_cdn(model_id: &str) -> bool {
    // llama3.2-3b was uploaded on 2026-08-09 (verified: 2,019,377,696 bytes,
    // GGUF magic) because it is the engine for the 8 GB tier.
    // gemma4-e2b's weights and projector were uploaded on 2026-09-21 and
    // verified by scripts/check-model-cdn.mjs, so it is servable and no longer
    // listed here.
    // mellum2-12b was uploaded on 2026-09-22 — 8,071,293,600 bytes on the CDN,
    // matching `size_bytes` exactly. Its first attempt died in five seconds
    // with no steps, which read like a CDN fault and was the org's Actions
    // allowance running out.
    !matches!(
        model_id,
        "qwen25-vl-3b-action" | "qwen25-vl-7b-action"
    )
}

/// Best general-purpose model given usable RAM and GPU VRAM.
pub fn recommended_model_for_hw(total_ram_gb: u64, gpu_vram_gb: u64) -> &'static ModelEntry {
    let usable = usable_ram_gb(total_ram_gb);

    let mut ram_best_idx = 0usize;
    for (i, model) in MODELS.iter().enumerate() {
        if model.coding_specialist || model.vision_captioner || model.vision_action || only_to_try(model) {
            continue;
        }
        // Never recommend something we cannot deliver: a 4-5 GB VRAM machine
        // used to land on Qwen3.5 4B, whose download 404s.
        if !model_available_on_cdn(model.id) {
            continue;
        }
        if usable >= model.min_ram_gb {
            ram_best_idx = i;
        } else {
            break;
        }
    }

    let vram_best_idx = if gpu_vram_gb > 0 {
        let mut best = 0usize;
        for (i, model) in MODELS.iter().enumerate() {
            if model.coding_specialist || model.vision_captioner || model.vision_action || only_to_try(model) {
                continue;
            }
            if !model_available_on_cdn(model.id) {
                continue;
            }
            // Keep visionless models out of the 12 GB slot (where Gemma 4 12B IQ4_XS
            // gives native vision + 6 GB context headroom), while allowing verified
            // 16 GB+ MoE powerhouse Qwen 4 35B-A3B (vision falls back to image reader).
            if model.mmproj_filename.is_none() && model.min_vram_gb >= 10 && model.id != "qwen4-35b-a3b" {
                continue;
            }
            // MODELS is not strictly sorted by min_vram_gb (e.g. 8 GB entries
            // sit before gemma4-e4b's 6 GB), so never break early here.
            if gpu_vram_gb >= model.min_vram_gb {
                best = i;
            }
        }
        best
    } else {
        0
    };

    // Universal default (product decision 2026-07-05): Gemma 4 E4B is the
    // automatic engine for EVERYONE it fits — it's smart enough for what
    // GreenCube is for, and it's the only entry with native vision wired
    // (audio-capable projector too). Better hardware makes it FASTER, not
    // different. Bigger general models stay manually selectable, and the
    // reasoning/coding specialists keep their high-end bundle slots — they
    // are just never the automatic recommendation.
    //
    // Amended 2026-09-21: the cap no longer applies to the top tier. It was
    // written when better hardware only meant a faster E4B, which left a
    // machine with 48 GB of memory and a real graphics card running exactly
    // what a 16 GB laptop runs — and docs/TIERS.md promised that tier "the
    // largest that fits" the whole time. A tier exists to withhold something;
    // there is nothing left to withhold at the top.
    //
    // The bar is deliberately high, and it is BOTH numbers. Memory alone is not
    // enough: 64 GB of RAM with weak graphics runs a 17 GB model on the
    // processor at a few words a second, which is worse than a fast E4B, not
    // better. It also has to be a model that can still see — every Gemma above
    // E4B ships a projector, so this stays true as the catalog grows.
    // Dream Model Ladder (10 Dec 2026):
    //   - 8-14 GB laptop (no GPU):     Cube 2B (Gemma 4 E2B Q4_K_M, 2.9 GB)
    //   - 16+ GB laptop or 4 GB GPU:   Cube 4B (Gemma 4 E4B UD-Q4_K_XL, 3.9 GB)
    //   - 6 GB GPU (12+ GB RAM):       Cube 12B Compact (UD-IQ3_XXS, 4.3 GB -> 1.7 GB headroom)
    //   - 8-14 GB GPU (12+ GB RAM):    Cube 12B (IQ4_XS, 5.9 GB -> 2-6 GB headroom)
    //   - 16-19 GB GPU (16+ GB RAM):   Qwen 4 35B-A3B (UD-IQ2_XXS, 11.1 GB active -> 5 GB headroom)
    //   - 20-24+ GB GPU (24+ GB RAM):  Cube 26B (Gemma 4 26B-A4B MXFP4, 15.4 GB -> 8.5 GB headroom)
    const UNIVERSAL_DEFAULT_ID: &str = FULL_ENGINE_ID;
    const UNCAPPED_MIN_RAM_GB: u64 = 12;
    const UNCAPPED_MIN_VRAM_GB: u64 = 6;
    let machine_has_room_for_more =
        total_ram_gb >= UNCAPPED_MIN_RAM_GB && gpu_vram_gb >= UNCAPPED_MIN_VRAM_GB;
    // Uncapped means "as large as the CARD can hold with generous context headroom"
    // — never handing a model that starves KV cache or spills onto CPU.
    let universal_cap = if machine_has_room_for_more {
        vram_best_idx
    } else {
        MODELS
            .iter()
            .position(|m| m.id == UNIVERSAL_DEFAULT_ID)
            .unwrap_or(usize::MAX)
    };

    // Small-RAM tier (product decision 2026-08-09). Gemma is ~3.9 GB of weights
    // plus a context; on an 8 GB machine that leaves the OS fighting for what is
    // left, and the honest experience is paging, not thinking. The Quick engine
    // (FAST_ENGINE_ID) is about two thirds of that and leaves the OS room, with
    // answers that are good enough for what GreenCube is for.
    //
    // RAM, not VRAM, decides it: a machine with a real GPU can hold Gemma in
    // VRAM regardless of how little system memory it has, so the rule only
    // applies when there is no GPU big enough to take Gemma (its min_vram_gb).
    // This picks from specs alone (RAM + VRAM), because at first run nothing is
    // downloaded yet and there is nothing to time. Specs are the stand-in, not
    // the intended answer, and they are wrong often enough to matter: Pawel's
    // 48 GB desktop reads as the roomiest machine we have ever seen and its
    // 8 GB card is the real ceiling (docs/MEASUREMENTS.md).
    //
    // Half-closed 2026-09-22. The wizard now times the engines it just
    // downloaded (`run_tune_up`) and, when writing comes back under 6 tok/s,
    // says so and offers the quicker engine in one click. So a wrong guess is
    // caught within a minute of being made, by a measurement, on the machine
    // itself.
    //
    // What is still open: that correction is a one-off in the wizard, and this
    // function keeps answering from specs every time it is asked afterwards.
    // The saved benchmark should feed back in here, so a machine that has been
    // measured is never re-judged on its specification.
    const SMALL_RAM_DEFAULT_ID: &str = FAST_ENGINE_ID;
    const SMALL_RAM_MAX_GB: u64 = SMALL_RAM_TIER_MAX_GB;
    let gemma_min_vram = MODELS
        .iter()
        .find(|m| m.id == UNIVERSAL_DEFAULT_ID)
        .map(|m| m.min_vram_gb)
        .unwrap_or(6);
    if total_ram_gb <= SMALL_RAM_MAX_GB && gpu_vram_gb < gemma_min_vram {
        if let Some(small) = MODELS
            .iter()
            .find(|m| m.id == SMALL_RAM_DEFAULT_ID)
            .filter(|m| model_available_on_cdn(m.id))
        {
            return small;
        }
    }

    &MODELS[ram_best_idx.max(vram_best_idx).min(universal_cap)]
}

pub fn recommended_model(total_ram_gb: u64) -> &'static ModelEntry {
    recommended_model_for_hw(total_ram_gb, 0)
}

/// Best coding-focused model for a machine's RAM and effective GPU VRAM.
/// Powers onboarding's "Everyday vs. Mostly Code" two-choice picker so coding
/// users get Qwen3.5 4B on laptops / 6 GB GPUs, Qwen3.5 9B on 8–12 GB GPUs,
/// and Qwen 4 35B MoE on 16+ GB GPUs (always downloadable via CDN or HF fallback).
pub fn recommended_coding_model_for_hw(total_ram_gb: u64, effective_vram_gb: u64) -> &'static ModelEntry {
    let preferred_id = if effective_vram_gb >= 16 && total_ram_gb >= 16 {
        "qwen4-35b-a3b"
    } else if effective_vram_gb >= 7 && total_ram_gb >= 12 {
        // effective_vram_gb(8) == 7 (1 GB WDDM headroom on 8 GB cards), so >= 7
        // catches 8 GB, 10 GB, and 12 GB GPUs cleanly.
        "qwen3.5-9b"
    } else {
        "qwen3.5-4b"
    };
    MODELS
        .iter()
        .find(|m| m.id == preferred_id && model_available_on_cdn(m.id))
        .unwrap_or_else(|| recommended_model_for_hw(total_ram_gb, effective_vram_gb))
}

/// Sparse MoE alternative surfaced on the choosing ladder for modern multi-core
/// CPU-only laptops (12+ GB RAM, >= 8 CPU threads, < 6 GB dedicated VRAM).
/// LFM2.5 8B-A1B activates ~1B parameters per token (speed vs. dense 4B to be
/// verified by 3-run interleaved medians before any marketing claim).
pub fn cpu_fast_moe_for_hw(
    total_ram_gb: u64,
    effective_vram_gb: u64,
    cpu_threads: u64,
) -> Option<&'static ModelEntry> {
    if effective_vram_gb >= 6 || total_ram_gb < 12 || cpu_threads < 8 {
        return None;
    }
    MODELS
        .iter()
        .find(|m| m.id == "lfm2.5-8b-a1b" && model_available_on_cdn(m.id))
}

pub fn fallback_models(total_ram_gb: u64) -> Vec<&'static ModelEntry> {
    let selected = recommended_model(total_ram_gb);
    fallback_models_from(selected)
}

pub fn fallback_models_from(selected: &'static ModelEntry) -> Vec<&'static ModelEntry> {
    let selected_index = MODELS
        .iter()
        .position(|model| model.id == selected.id)
        .unwrap_or(0);

    MODELS[..=selected_index]
        .iter()
        .filter(|m| !m.coding_specialist && !m.vision_captioner && !m.vision_action)
        // A fallback the CDN cannot serve is not a fallback.
        .filter(|m| model_available_on_cdn(m.id) || installed_path(m).is_some())
        .rev()
        .collect()
}

/// Every general chat engine, in the order to look for one ON DISK: the
/// recommendation first, then lighter engines closest first (all that
/// `fallback_models_from` searches), then heavier ones in catalog order.
///
/// Searching only lighter engines can leave someone with no model at all. Anyone
/// set up before 2026-08-09 on a machine of 14 GB or less has Gemma installed and
/// no saved choice; once the small-RAM default became Llama, Gemma was outside the
/// search, so chat would report "No model file found" with Gemma sitting in the
/// folder. An installed heavier engine is still worth trying: the memory preflight
/// refuses it gracefully if the machine genuinely cannot hold it.
pub fn installed_search_order(selected: &'static ModelEntry) -> Vec<&'static ModelEntry> {
    let selected_index = MODELS
        .iter()
        .position(|model| model.id == selected.id)
        .unwrap_or(0);
    MODELS[..=selected_index]
        .iter()
        .rev()
        .chain(MODELS[selected_index + 1..].iter())
        .filter(|m| !m.coding_specialist && !m.vision_captioner && !m.vision_action)
        .collect()
}

pub fn find_reasoning_pair(model: &'static ModelEntry) -> Option<&'static ModelEntry> {
    model
        .reasoning_pair_id
        .and_then(|id| MODELS.iter().find(|m| m.id == id))
}

/// Common places people ALREADY keep GGUF models — so someone who downloaded
/// one through LM Studio, the HuggingFace cache, Jan, GPT4All, or just their
/// browser doesn't have to download it again. Searched as a fallback after our
/// own models_dir(). (A true whole-disk scan would be too slow on every launch;
/// these cover essentially everyone.)
fn extra_model_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok();
    if let Some(home) = home {
        let h = PathBuf::from(home);
        for rel in [
            "Downloads",
            "Desktop",
            "Documents",
            "OneDrive/Desktop",
            "OneDrive/Documents",
            "models",
            ".lmstudio/models",
            ".cache/lm-studio/models",
            ".cache/huggingface/hub",
            ".jan/models",
            "jan/models",
            ".cache/gpt4all",
            "AppData/Local/nomic.ai/GPT4All",
            "AppData/Local/llama.cpp",
            // Ollama keeps its engines as sha256-named blobs; they are found by
            // size (see `index_by_size`).
            ".ollama/models/blobs",
        ] {
            roots.push(h.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR)));
        }
    }
    // The folders people make for engines on other drives: D:\models, E:\AI…
    if cfg!(windows) {
        for drive in b'C'..=b'Z' {
            for name in ["models", "Models", "AI", "LLM", "llm", "gguf"] {
                let path = PathBuf::from(format!("{}:\\{name}", drive as char));
                if path != models_dir() && path.is_dir() {
                    roots.push(path);
                }
            }
        }
    }
    // And any folder the person pointed GreenCube at in Settings.
    if let Ok(folders) = chosen_model_folders().lock() {
        roots.extend(folders.iter().cloned());
    }
    roots
}

/// Folders the person added in Settings → AI ("Look in another folder").
fn chosen_model_folders() -> &'static Mutex<Vec<PathBuf>> {
    static FOLDERS: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    FOLDERS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Replace the chosen folders (read from settings at launch, and again when
/// one is added) and search again.
pub fn set_chosen_model_folders(folders: Vec<PathBuf>) {
    if let Ok(mut chosen) = chosen_model_folders().lock() {
        *chosen = folders;
    }
    rescan_external_models();
}

/// Engines found outside GreenCube's own folder: by file name, and by exact
/// size for files that were renamed or stored under a hash (Ollama).
#[derive(Default)]
struct ExternalIndex {
    by_name: HashMap<String, PathBuf>,
    by_size: HashMap<u64, PathBuf>,
}

fn external_index() -> &'static Mutex<Option<ExternalIndex>> {
    static INDEX: OnceLock<Mutex<Option<ExternalIndex>>> = OnceLock::new();
    INDEX.get_or_init(|| Mutex::new(None))
}

/// Forget the search, so the next look finds new folders and files.
pub fn rescan_external_models() {
    if let Ok(mut index) = external_index().lock() {
        *index = None;
    }
}

/// One bounded pass over the fallback roots. Built on first use and kept
/// until `rescan_external_models`; depth + entry budget keep it fast and
/// immune to symlink cycles (HF cache).
fn build_external_index() -> ExternalIndex {
    let mut index = ExternalIndex::default();
    // Only sizes a catalog engine actually has are worth remembering.
    let wanted: std::collections::HashSet<u64> = MODELS.iter().map(|m| m.size_bytes).collect();
    for root in extra_model_roots() {
        let mut budget: u32 = 8_000;
        collect_gguf(&root, 6, &mut budget, &wanted, &mut index);
    }
    index
}

fn collect_gguf(
    dir: &Path,
    depth: u8,
    budget: &mut u32,
    wanted: &std::collections::HashSet<u64>,
    out: &mut ExternalIndex,
) {
    if depth == 0 || *budget == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let path = entry.path();
        // path.is_file()/is_dir() follow symlinks (HF cache snapshots symlink to
        // blobs while keeping the original .gguf filename).
        if path.is_file() {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = crate::text_safe::lower(&name);
            let gguf_name = lower.ends_with(".gguf");
            if gguf_name {
                out.by_name.entry(lower.clone()).or_insert_with(|| path.clone());
            }
            if gguf_name || lower.starts_with("sha256-") {
                if let Ok(meta) = path.metadata() {
                    if wanted.contains(&meta.len()) && starts_with_gguf_magic(&path) {
                        out.by_size.entry(meta.len()).or_insert(path);
                    }
                }
            }
        } else if path.is_dir() {
            collect_gguf(&path, depth - 1, budget, wanted, out);
        }
    }
}

/// Every GGUF file opens with the four bytes "GGUF".
fn starts_with_gguf_magic(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut magic))
        .map(|_| &magic == b"GGUF")
        .unwrap_or(false)
}

/// Where a catalog engine is outside GreenCube's own folder, if anywhere: the
/// same file name, or failing that a GGUF of exactly its size — a renamed copy,
/// or Ollama's hash-named one. Sizes are exact to the byte, and no two catalog
/// engines share one.
fn external_path(model: &ModelEntry, names: &[&str]) -> Option<PathBuf> {
    let mut guard = external_index().lock().ok()?;
    let index = guard.get_or_insert_with(build_external_index);
    names
        .iter()
        .find_map(|name| index.by_name.get(&name.to_lowercase()).cloned())
        .or_else(|| index.by_size.get(&model.size_bytes).cloned())
}

pub fn installed_path(model: &ModelEntry) -> Option<PathBuf> {
    let names = std::iter::once(model.filename).chain(model.legacy_filenames.iter().copied());
    // Fast path: our own models dir (kept fresh so a just-finished download is
    // seen immediately, without relying on the cached external index).
    for filename in names.clone() {
        let path = models_dir().join(filename);
        if path.exists() {
            return Some(path);
        }
    }
    // Fallback: a model the user already has elsewhere on the machine.
    let names: Vec<&str> = names.collect();
    external_path(model, &names)
}

/// A user-supplied `.gguf` model outside the curated `MODELS` catalog ("Bring Your Own Model").
#[derive(Debug, Clone)]
pub struct CustomLocalModel {
    pub id: String,
    pub display_name: String,
    pub filename: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

fn known_catalog_filenames_lower() -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    for m in MODELS {
        set.insert(m.filename.to_ascii_lowercase());
        for leg in m.legacy_filenames {
            set.insert(leg.to_ascii_lowercase());
        }
        if let Some(mm) = m.mmproj_filename {
            set.insert(mm.to_ascii_lowercase());
        }
        for (part, _, _) in extra_split_parts(m) {
            set.insert(part.to_ascii_lowercase());
        }
        if let Some((mtp, _, _)) = mtp_companion_asset(m.id) {
            set.insert(mtp.to_ascii_lowercase());
        }
    }
    set
}

/// True when `filename` looks like a standalone chat `.gguf` (not a catalog file,
/// multimodal projector, MTP drafter, embedding/image helper, or secondary split shard).
pub fn is_custom_gguf_candidate(filename: &str, size_bytes: u64) -> bool {
    const MIN_CUSTOM_MODEL_BYTES: u64 = 250 * 1024 * 1024; // 250 MiB floor skips tiny helper blobs
    if size_bytes < MIN_CUSTOM_MODEL_BYTES {
        return false;
    }
    let lower = filename.to_ascii_lowercase();
    if !lower.ends_with(".gguf") {
        return false;
    }
    if lower.contains("mmproj")
        || lower.starts_with("mtp-")
        || lower.contains("-mtp-")
        || lower.contains("embed")
        || lower.contains("z_image")
        || lower.contains("flux")
        || lower.contains("sdxl")
        || lower.contains("vae")
        || lower.contains("moondream")
    {
        return false;
    }
    // Skip secondary shards of split GGUFs (keep only shard 00001-of- or non-split files).
    if let Some(idx) = lower.find("-of-") {
        if idx >= 6 {
            let prefix = &lower[idx - 6..idx];
            if prefix.starts_with('-')
                && prefix[1..].chars().all(|c| c.is_ascii_digit())
                && &prefix[1..] != "00001"
            {
                return false;
            }
        }
    }
    !known_catalog_filenames_lower().contains(&lower)
}

fn pretty_custom_model_name(filename: &str) -> String {
    let mut base = filename.strip_suffix(".gguf").or_else(|| filename.strip_suffix(".GGUF")).unwrap_or(filename).to_string();
    if let Some(idx) = base.to_ascii_lowercase().find("-00001-of-") {
        base.truncate(idx);
    }
    let cleaned = base.replace('_', " ");
    let trimmed = cleaned.trim();
    if trimmed.len() > 36 {
        format!("{}…", trimmed.chars().take(35).collect::<String>().trim_end())
    } else if trimmed.is_empty() {
        filename.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Discover user-supplied `.gguf` models placed in `models_dir()` or explicitly added
/// via Settings -> Engine -> "Look in another folder".
pub fn discover_custom_models() -> Vec<CustomLocalModel> {
    let mut roots = vec![models_dir()];
    if let Ok(folders) = chosen_model_folders().lock() {
        roots.extend(folders.iter().cloned());
    }
    let known_sizes: std::collections::HashSet<u64> = MODELS.iter().map(|m| m.size_bytes).collect();
    let mut seen_ids = std::collections::HashSet::new();
    let mut out = Vec::new();

    fn walk(
        dir: &Path,
        depth: u8,
        budget: &mut u32,
        known_sizes: &std::collections::HashSet<u64>,
        seen_ids: &mut std::collections::HashSet<String>,
        out: &mut Vec<CustomLocalModel>,
    ) {
        if depth == 0 || *budget == 0 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            let path = entry.path();
            if path.is_file() {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let Ok(meta) = path.metadata() else {
                    continue;
                };
                let size = meta.len();
                if known_sizes.contains(&size) || !is_custom_gguf_candidate(name, size) {
                    continue;
                }
                if !starts_with_gguf_magic(&path) {
                    continue;
                }
                let id = format!("custom:{}", name.to_ascii_lowercase());
                if seen_ids.insert(id.clone()) {
                    out.push(CustomLocalModel {
                        id,
                        display_name: pretty_custom_model_name(name),
                        filename: name.to_string(),
                        path,
                        size_bytes: size,
                    });
                }
            } else if path.is_dir() {
                walk(&path, depth - 1, budget, known_sizes, seen_ids, out);
            }
        }
    }

    for root in roots {
        let mut budget: u32 = 2_000;
        walk(&root, 4, &mut budget, &known_sizes, &mut seen_ids, &mut out);
    }
    out.sort_by(|a, b| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()));
    out
}

/// Resolve either a curated catalog model id OR a user-supplied `custom:<filename>` id
/// to its installed `(PathBuf, display_name)`.
pub fn resolve_model_by_id(id: &str) -> Option<(PathBuf, String)> {
    if let Some(entry) = MODELS.iter().find(|m| m.id == id) {
        return installed_path(entry).map(|p| (p, entry.display_name.to_string()));
    }
    if id.starts_with("custom:") {
        return discover_custom_models()
            .into_iter()
            .find(|c| c.id == id)
            .map(|c| (c.path, c.display_name));
    }
    None
}

/// True when `id` refers to either a known catalog entry or an installed custom `.gguf`.
pub fn is_known_or_custom_model_id(id: &str) -> bool {
    MODELS.iter().any(|m| m.id == id)
        || (id.starts_with("custom:") && discover_custom_models().iter().any(|c| c.id == id))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelLegalProfile {
    pub license: &'static str,
    pub governance: &'static str,
}

/// Exact legal/governance classification for every artifact GreenCube offers.
/// Keep this exhaustive: a new catalog entry must fail the test below until it
/// has been deliberately classified and added to the distribution notices.
pub fn legal_profile(model_id: &str) -> Option<ModelLegalProfile> {
    let profile = match model_id {
        "phi4-mini" | "ornith1.5-9b" | "ornith1.5-35b-a3b" => ModelLegalProfile {
            license: "MIT",
            governance: "greencube-direct",
        },
        "llama3.2-3b" | "llama3-8b" => ModelLegalProfile {
            license: "Llama Community License",
            governance: "meta-policy",
        },
        "lfm2.5-8b-a1b" => ModelLegalProfile {
            license: "LFM Open License 1.0",
            governance: "commercial-threshold",
        },
        | "qwen3.5-4b"
        | "qwen3.5-9b"
        | "qwen3-14b"
        | "qwen4-35b-a3b"
        | "qwen25-coder-32b"
        | "qwen3.8-27b"
        | "qwen3.6-35b-a3b"
        | "qwen3-coder-30b-a3b"
        | "minicpm5-2b"
        | "gpt-oss-20b"
        | "muse-glimmer-1.5-30b-compact"
        | "muse-glimmer-1.5-30b"
        | "qwen25-vl-3b-action"
        | "qwen25-vl-7b-action"
        | "gemma4-e2b"
        | "mellum2-12b"
        | "gemma4-e4b"
        | "gemma4-12b-compact"
        | "gemma4-12b"
        | "gemma4-26b-moe"
        | "inkling2-mini"
        | "gemma4-31b"
        | "moondream2" => ModelLegalProfile {
            license: "Apache-2.0",
            governance: "greencube-direct",
        },
        _ => return None,
    };
    Some(profile)
}

#[derive(Serialize, Clone)]
pub struct ModelStatus {
    pub id: String,
    pub name: String,
    /// Short label for tight UI (the picker button). `name` carries the size
    /// too, which is right for a list row and far too long for a chip.
    pub display_name: String,
    pub blurb: String,
    pub filename: String,
    pub size_bytes: u64,
    pub min_ram_gb: u64,
    pub min_vram_gb: u64,
    pub recommended: bool,
    pub downloaded: bool,
    pub path: String,
    pub coding_specialist: bool,
    pub agent_coding: bool,
    pub vision_captioner: bool,
    pub vision_action: bool,
    /// True when this general model carries its own multimodal projector —
    /// it can read images itself, so no separate captioner download is needed.
    pub native_vision: bool,
    /// The model is here but its eyes are not: `native_vision`, downloaded, and
    /// no projector file on disk.
    ///
    /// This happens to anyone who installed an engine BEFORE we gave it vision
    /// (a real user, 2026-09-19): the weights are present so everything reports
    /// "installed", and every image then fails with a message pointing at a
    /// Settings screen that offered nothing to install. Downloading the model
    /// again repairs it — `download_single_file` keeps the valid weights and
    /// fetches only what is missing — but nothing in the app ever offered to.
    pub vision_incomplete: bool,
    /// Bytes the projector alone would cost, so the offer can say so.
    pub mmproj_size_bytes: u64,
    /// This machine can run it — counting the graphics card and system memory
    /// together, because a model too big for the card now runs across both.
    pub runs_here: bool,
    /// It runs, but not entirely on the card, so it will be slower than one
    /// that fits. Worth saying out loud rather than offering them as equals.
    pub runs_partly_on_processor: bool,
    /// Most of its weights are asleep for any given word, which is why a big
    /// one of these can be quick on a modest card.
    pub mixture_of_experts: bool,
    /// True when the user has an older/legacy quant of this model on disk and a
    /// verified newer replacement file is available to upgrade & replace it.
    pub upgrade_available: bool,
    pub privacy_mode: &'static str,
    pub license: &'static str,
    pub governance: &'static str,
}

pub fn list_model_statuses() -> Vec<ModelStatus> {
    build_model_statuses(None)
}

pub fn list_model_statuses_for_ram(total_ram_gb: u64) -> Vec<ModelStatus> {
    build_model_statuses(Some(recommended_model(total_ram_gb).id))
}

pub fn list_model_statuses_for_recommended(recommended_id: &str) -> Vec<ModelStatus> {
    build_model_statuses(Some(recommended_id))
}

fn build_model_statuses(recommended_id: Option<&str>) -> Vec<ModelStatus> {
    // Read the machine once for the whole list. "Can this run here" used to be
    // answered from system memory alone, which was right while the card was
    // all-or-nothing and is wrong now that the fit splits a model across both.
    let machine = crate::hardware::detect();
    let mut statuses: Vec<ModelStatus> = MODELS
        .iter()
        // Hide what the CDN cannot serve, so nobody picks a model whose
        // download 404s — but keep showing one the user already has on disk,
        // because that copy still works.
        .filter(|m| model_available_on_cdn(m.id) || installed_path(m).is_some())
        .map(|m| {
            let legal = legal_profile(m.id).expect("every catalog model needs a legal profile");
            let installed_path = installed_path(m);
            let downloaded = installed_path.is_some();
            let upgrade_available = installed_path.as_ref().is_some_and(|p| {
                p.file_name().and_then(|n| n.to_str()) != Some(m.filename)
                    && !models_dir().join(m.filename).exists()
            });
            let path = installed_path.unwrap_or_else(|| models_dir().join(m.filename));

            ModelStatus {
                id: m.id.to_string(),
                name: m.name.to_string(),
                display_name: m.display_name.to_string(),
                blurb: m.blurb.to_string(),
                filename: m.filename.to_string(),
                size_bytes: m.size_bytes,
                min_ram_gb: m.min_ram_gb,
                min_vram_gb: m.min_vram_gb,
                recommended: recommended_id == Some(m.id),
                downloaded,
                path: path.to_string_lossy().to_string(),
                coding_specialist: m.coding_specialist,
                agent_coding: m.agent_coding_over.is_some(),
                vision_captioner: m.vision_captioner,
                vision_action: m.vision_action,
                native_vision: m.mmproj_filename.is_some()
                    && !m.vision_captioner
                    && !m.vision_action,
                vision_incomplete: downloaded && mmproj_missing(m),
                mmproj_size_bytes: m.mmproj_filename.map(expected_mmproj_size).unwrap_or(0),
                runs_here: machine_can_run(m, machine.total_ram_gb, machine.gpu_vram_gb),
                runs_partly_on_processor: runs_partly_on_processor(m, machine.gpu_vram_gb),
                mixture_of_experts: is_mixture_of_experts(m),
                upgrade_available,
                privacy_mode: "on-device",
                license: legal.license,
                governance: legal.governance,
            }
        })
        .collect();

    // Append any user-supplied custom .gguf models ("Bring Your Own Model") found in
    // models_dir() or folders the user explicitly added in Settings -> Engine.
    for custom in discover_custom_models() {
        let model_gb = custom.size_bytes.div_ceil(1024 * 1024 * 1024);
        let working_set_gb = (model_gb / 3).max(2);
        let runs_here = usable_ram_gb(machine.total_ram_gb) + machine.gpu_vram_gb >= model_gb + working_set_gb;
        let runs_partly = machine.gpu_vram_gb > 0 && machine.gpu_vram_gb < model_gb + 2;
        statuses.push(ModelStatus {
            id: custom.id,
            name: format!("{} ({:.1} GB)", custom.display_name, custom.size_bytes as f64 / 1e9),
            display_name: custom.display_name,
            blurb: "Custom local model (.gguf) you brought in.".to_string(),
            filename: custom.filename,
            size_bytes: custom.size_bytes,
            min_ram_gb: model_gb + working_set_gb,
            min_vram_gb: model_gb + 2,
            recommended: false,
            downloaded: true,
            path: custom.path.to_string_lossy().to_string(),
            coding_specialist: false,
            agent_coding: false,
            vision_captioner: false,
            vision_action: false,
            native_vision: false,
            vision_incomplete: false,
            mmproj_size_bytes: 0,
            runs_here,
            runs_partly_on_processor: runs_partly,
            mixture_of_experts: false,
            upgrade_available: false,
            privacy_mode: "on-device",
            license: "Custom GGUF",
            governance: "user-supplied",
        });
    }

    if let Some(recommended_id) = recommended_id {
        statuses.sort_by_key(|status| if status.id == recommended_id { 0 } else { 1 });
    }

    statuses
}

pub fn context_size_for_path(path: &str) -> u32 {
    let filename = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");

    lookup_by_filename(filename)
        .map(|m| m.context_size)
        .unwrap_or(32_768)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coding_suggestion_names_another_catalog_model() {
        for model in MODELS {
            if let Some(over) = model.agent_coding_over {
                assert_ne!(over, model.id, "{} is suggested over itself", model.id);
                assert!(MODELS.iter().any(|other| other.id == over), "{} is suggested over {over}, which is not in the catalog", model.id);
            }
        }
    }

    /// Engines in a folder the person chose are found, by name and by size.
    /// GC_MODEL_FOLDER=<folder with gemma-4-E2B…gguf> cargo test --lib
    /// models::tests::a_chosen_folder_is_searched -- --ignored --nocapture
    #[test]
    #[ignore = "manual: needs GC_MODEL_FOLDER with a real engine in it"]
    fn a_chosen_folder_is_searched() {
        let folder = std::env::var("GC_MODEL_FOLDER").expect("GC_MODEL_FOLDER");
        set_chosen_model_folders(vec![PathBuf::from(&folder)]);
        let found: Vec<(&str, PathBuf)> = MODELS
            .iter()
            .filter_map(|m| installed_path(m).map(|p| (m.id, p)))
            .collect();
        for (id, path) in &found {
            println!("{id}: {}", path.display());
        }
        assert!(found.iter().any(|(_, p)| p.starts_with(&folder)), "nothing found in {folder}");
    }



    /// Every engine whose id looks like a mixture of experts must be declared
    /// one, or the fit's expert trick is invisible to the tiering.
    #[test]
    fn mixture_of_experts_engines_are_all_declared() {
        for model in MODELS {
            let looks_moe = model.id.contains("moe")
                || model.id.contains("a1b")
                || model.name.contains("-A")
                || model.name.contains("MoE");
            assert_eq!(
                looks_moe,
                is_mixture_of_experts(model),
                "{} is not declared consistently",
                model.id
            );
        }
    }

    #[test]
    fn custom_gguf_candidate_filter_skips_helpers_and_secondary_shards() {
        let gb = 1024 * 1024 * 1024u64;
        assert!(is_custom_gguf_candidate("DeepSeek-R1-Distill-Qwen-7B-Q4_K_M.gguf", 4 * gb));
        assert!(is_custom_gguf_candidate("Mistral-Small-24B-Q4_K_M-00001-of-00002.gguf", 8 * gb));
        assert!(!is_custom_gguf_candidate("Mistral-Small-24B-Q4_K_M-00002-of-00002.gguf", 8 * gb));
        assert!(!is_custom_gguf_candidate("gemma-4-E2B-it-mmproj-F16.gguf", gb));
        assert!(!is_custom_gguf_candidate("mtp-gemma-4-E2B-it-Q8_0.gguf", gb));
        assert!(!is_custom_gguf_candidate("embeddinggemma-300m-q4_0.gguf", gb));
        assert!(!is_custom_gguf_candidate("z_image_turbo-Q4_K.gguf", 3 * gb));
        assert!(!is_custom_gguf_candidate("gemma-4-E2B-it-Q4_K_M.gguf", 3 * gb)); // already in catalog
        assert!(!is_custom_gguf_candidate("tiny-test.gguf", 50 * 1024 * 1024));
    }

    /// Memory pools add up now that the card takes what it can hold and the
    /// rest runs on the processor.
    #[test]
    fn a_card_and_memory_together_decide_what_runs() {
        let moe = MODELS
            .iter()
            .find(|m| m.id == "gemma4-26b-moe")
            .expect("the MoE engine is in the catalog");

        // 17 GB engine. 16 GB of memory and no card cannot hold it...
        assert!(!machine_can_run(moe, 16, 0));
        // ...and neither can a good card with nothing behind it.
        assert!(!machine_can_run(moe, 8, 12));
        // But 32 GB with a 12 GB card is 40 GB of usable memory between them,
        // which is the machine we used to tell "you need a stronger computer".
        assert!(machine_can_run(moe, 32, 12));
        // And plenty of memory alone still works, just slowly.
        assert!(machine_can_run(moe, 48, 0));
        // The boundary that caught us out: 16 GB with an 8 GB card adds up to
        // exactly the model plus a thin allowance, which is a pass on paper and
        // a swapping machine in life.
        assert!(
            !machine_can_run(moe, 16, 8),
            "a 16 GB laptop with an 8 GB card must not be offered a 16 GiB engine"
        );

        // A card smaller than the engine means part of it runs on the
        // processor, and the picker should say so.
        assert!(runs_partly_on_processor(moe, 12));
        assert!(!runs_partly_on_processor(moe, 24));
        // No card at all is not "partly" - it is all processor, said elsewhere.
        assert!(!runs_partly_on_processor(moe, 0));
    }

    /// Dream Model Ladder (10 Dec 2026): every hardware tier from 8 GB laptop to
    /// 24 GB workstation gets its blind-verified winner with generous context headroom.
    #[test]
    fn a_big_machine_with_a_real_card_gets_more_than_a_laptop() {
        // 8 GB laptop -> Cube 2B; 16-64 GB CPU-only -> Cube 4B.
        assert_eq!(recommended_model_for_hw(8, 0).id, FAST_ENGINE_ID);
        assert_eq!(recommended_model_for_hw(16, 0).id, FULL_ENGINE_ID);
        assert_eq!(
            recommended_model_for_hw(64, 0).id,
            FULL_ENGINE_ID,
            "plenty of RAM and no graphics card stays on the laptop engine"
        );
        // 4 GB GPU (GTX 1650) -> Cube 4B.
        assert_eq!(recommended_model_for_hw(16, 4).id, FULL_ENGINE_ID);
        // 6 GB GPU (GTX 1660 Super / RTX 3050 / 4050) -> Cube 12B Compact (4.3 GB -> 1.7 GB headroom).
        assert_eq!(recommended_model_for_hw(16, 6).id, "gemma4-12b-compact");
        // 8-12 GB GPU (RX 6600, RX 580, RTX 5060, RX 5700 XT, RTX 2080 Ti, RTX 3060 12 GB) -> Cube 12B IQ4_XS (5.9 GB -> 2-6 GB headroom).
        for (ram, vram) in [(16u64, 8u64), (32, 8), (48, 8), (128, 11), (32, 12)] {
            assert_eq!(
                recommended_model_for_hw(ram, vram).id,
                "gemma4-12b",
                "{ram} GB RAM + {vram} GB VRAM should get Cube 12B IQ4_XS with generous headroom"
            );
        }
        // 16 GB GPU (RTX 4060 Ti 16 GB / 4080 / RX 7800 XT) -> Qwen 4 35B-A3B (11.1 GB active -> 5 GB headroom).
        assert_eq!(recommended_model_for_hw(32, 16).id, "qwen4-35b-a3b");
        // 24 GB GPU (RTX 3090 / 4090 / L4) -> Cube 26B MXFP4 (15.4 GB -> 8.5 GB headroom, native vision).
        let big = recommended_model_for_hw(48, 24);
        assert_eq!(big.id, "gemma4-26b-moe");
        assert!(
            big.mmproj_filename.is_some(),
            "{} would cost the machine its eyes",
            big.id
        );
        // Never recommend a model that exceeds the card's VRAM.
        for (ram, vram) in [(128u64, 12u64), (64, 8), (48, 10), (16, 6), (32, 16), (48, 24)] {
            let pick = recommended_model_for_hw(ram, vram);
            assert!(
                pick.min_vram_gb <= vram,
                "{ram} GB + {vram} GB VRAM picked {} which wants {} GB of VRAM",
                pick.id,
                pick.min_vram_gb
            );
        }
    }

    /// The two-engine strategy: the Quick engine carries small machines and
    /// Gemma E4B carries the rest. E4B on 8 GB means paging, not thinking.
    ///
    /// Asserted against FAST_ENGINE_ID rather than a name, because which model
    /// fills that slot is a measurement we keep redoing — Llama 3.2 3B, then
    /// Phi-4 Mini, then Gemma 4 E2B — and the rule being tested is the tiering,
    /// not the winner.
    #[test]
    fn small_ram_machines_get_the_quick_engine_and_everyone_else_gets_gemma() {
        for ram in [4u64, 8, 12, 14] {
            assert_eq!(
                recommended_model_for_hw(ram, 0).id,
                FAST_ENGINE_ID,
                "{ram} GB with no GPU should get the small engine"
            );
        }
        for ram in [16u64, 24, 32, 64] {
            assert_eq!(
                recommended_model_for_hw(ram, 0).id,
                "gemma4-e4b",
                "{ram} GB should get the all-rounder"
            );
        }
    }

    /// A real GPU can hold Gemma whatever the system RAM is, so the small-RAM
    /// rule must not downgrade a machine that is actually capable.
    /// The middle band is the point: on 16 GB both engines are defensible, so
    /// the app must ASK rather than decide. Above and below, there is no
    /// question worth asking.
    #[test]
    fn only_the_borderline_band_asks_the_user_to_choose() {
        for ram in [4u64, 8, 12, 14] {
            assert!(
                !machine_should_choose_engine(ram, 0),
                "{ram} GB is not borderline"
            );
        }
        for ram in [15u64, 16, 18, 20] {
            assert!(machine_should_choose_engine(ram, 0), "{ram} GB should ask");
        }
        // No upper bound any more: a 32 GB desktop still contains someone who
        // might prefer instant replies to a bigger model.
        for ram in [21u64, 24, 32, 64] {
            assert!(
                machine_should_choose_engine(ram, 0),
                "{ram} GB should be asked too"
            );
        }
        // A GPU that can hold Gemma settles it without asking.
        assert!(!machine_should_choose_engine(16, 8));
    }

    #[test]
    fn a_gpu_big_enough_for_gemma_beats_the_small_ram_rule() {
        assert_eq!(recommended_model_for_hw(8, 8).id, "gemma4-e4b");
        // ...but a token amount of VRAM is not a GPU worth planning around.
        assert_eq!(recommended_model_for_hw(8, 2).id, FAST_ENGINE_ID);
    }

    /// Pawel's PC (48 GB RAM + RX 5700 XT 8 GB) and all 8 GB GPU cards (RTX 5060,
    /// RX 6600, RX 580) now get the blind-verified 8 GB GPU winner: Gemma 4 12B IQ4_XS
    /// (5.94 GB, 15/20 Hard Suite with 0 BADs, 2+ GB VRAM headroom, +34% MTP turbo).
    #[test]
    fn the_automatic_engine_is_the_one_that_measured_fastest() {
        assert_eq!(recommended_model_for_hw(48, 8).id, "gemma4-12b");
    }

    #[test]
    fn we_never_recommend_a_model_the_cdn_cannot_serve() {
        // A 4-5 GB VRAM machine used to be recommended Qwen3.5 4B, whose
        // download 404s. Check the whole plausible hardware range, not one case.
        for ram in [4u64, 8, 16, 24, 32, 48, 64, 128] {
            for vram in [0u64, 2, 4, 6, 8, 12, 16, 24, 48] {
                let model = recommended_model_for_hw(ram, vram);
                assert!(
                    model_available_on_cdn(model.id),
                    "recommended {} for {ram} GB RAM / {vram} GB VRAM, but it is not on the CDN",
                    model.id
                );
            }
        }
    }

    #[test]
    fn test_usable_ram_gb() {
        assert_eq!(usable_ram_gb(8), 4);
        assert_eq!(usable_ram_gb(16), 12);
        assert_eq!(usable_ram_gb(32), 27);
        assert_eq!(usable_ram_gb(48), 40);
        assert_eq!(usable_ram_gb(64), 54);
        assert_eq!(usable_ram_gb(96), 81);
        assert_eq!(usable_ram_gb(128), 108);
    }

    #[test]
    fn test_no_model_min_ram_below_file_size() {
        for m in MODELS.iter() {
            if m.min_ram_gb == 0 {
                continue;
            }
            let file_gb = m.size_bytes / (1024 * 1024 * 1024);
            assert!(
                m.min_ram_gb > file_gb,
                "Model {} has min_ram_gb={} but file is {} GB",
                m.id,
                m.min_ram_gb,
                file_gb
            );
        }
    }

    #[test]
    fn test_list_model_statuses_for_ram_marks_recommended() {
        // Universal default policy: Gemma 4 E4B is the recommendation at every
        // RAM tier (bigger machines just run it faster).
        for ram in [16u64, 26, 43, 52] {
            let statuses = list_model_statuses_for_ram(ram);
            assert!(
                statuses
                    .iter()
                    .any(|s| s.id == "gemma4-e4b" && s.recommended),
                "gemma4-e4b should be recommended at {ram} GB"
            );
        }
    }

    #[test]
    fn test_models_dir_is_not_empty() {
        let dir = models_dir();
        assert!(!dir.as_os_str().is_empty());
    }

    #[test]
    fn test_recommended_ctx_scales_with_memory() {
        // Expectations reflect the Q8_0-doubled ceilings (commit 280c776) and the
        // byte-precise model size (phi 2.5e9 bytes = 2.33 GiB, so 4 GB avail leaves
        // ~0.67 GB for KV → the 8192 tier, not 4096).
        let phi = &MODELS[0]; // phi4-mini, 2.5 GB
        assert_eq!(recommended_ctx(phi, 4), 8_192);
        // 32k, not 16k, since 2026-09-21: Phi-4 Mini is trained for 131k and
        // was declared at 16k, so its own entry was silently doing the
        // clamping. With that corrected the memory ladder decides, and 8 GB
        // free leaves ~4.7 GB for a cache that costs 2.0 GB at this window.
        assert_eq!(recommended_ctx(phi, 8), 32_768);

        let qwen14 = MODELS.iter().find(|m| m.id == "qwen3-14b").unwrap();
        assert_eq!(recommended_ctx(qwen14, 12), 16_384);
        assert_eq!(recommended_ctx(qwen14, 16), 32_768);
        assert_eq!(recommended_ctx(qwen14, 24), 32_768);
    }

    /// Thrive, and why there is no tier above it. A workstation is not a
    /// different kind of machine, it is this one with more room — so the room
    /// keeps buying context instead of stopping at a number chosen for laptops.
    /// The only ceiling left is the model's own trained context.
    #[test]
    fn a_big_machine_is_not_held_to_a_laptop_ceiling() {
        let phi = &MODELS[0];
        // 40 GB free is past every rung of the ladder: what comes back is the
        // model's own limit, not one of ours.
        assert_eq!(
            recommended_ctx(phi, 40),
            phi.context_size,
            "a workstation should get the whole context the model was trained for"
        );
        // And the ladder still rises in between rather than jumping.
        let below = recommended_ctx(phi, 12);
        let above = recommended_ctx(phi, 24);
        assert!(
            below <= above,
            "more free memory must never buy less context ({below} then {above})"
        );
    }

    /// The stranding case: an older install has Gemma on disk and no saved choice,
    /// and the machine now recommends the small engine. The search for an installed
    /// engine must still reach Gemma, and must not leave any chat engine out.
    #[test]
    fn the_installed_search_reaches_heavier_engines_too() {
        let small = MODELS.iter().find(|m| m.id == FAST_ENGINE_ID).unwrap();
        let ids: Vec<&str> = installed_search_order(small).iter().map(|m| m.id).collect();

        assert_eq!(ids[0], FAST_ENGINE_ID, "the recommendation is tried first");
        assert!(
            ids.contains(&FULL_ENGINE_ID),
            "a heavier installed engine is searched"
        );

        // Lighter engines keep their place straight after the recommendation.
        let idx = MODELS.iter().position(|m| m.id == FAST_ENGINE_ID).unwrap();
        let closest_lighter = MODELS[..idx]
            .iter()
            .rev()
            .find(|m| !m.coding_specialist && !m.vision_captioner && !m.vision_action);
        if let Some(lighter) = closest_lighter {
            assert_eq!(ids[1], lighter.id, "the closest lighter engine comes next");
        }

        let general = MODELS
            .iter()
            .filter(|m| !m.coding_specialist && !m.vision_captioner && !m.vision_action)
            .count();
        assert_eq!(
            ids.len(),
            general,
            "every chat engine is searched exactly once"
        );
    }

    /// Setup names engines only through these ids, so they must be real chat engines.
    #[test]
    fn the_engines_setup_offers_are_in_the_catalog() {
        for id in [FAST_ENGINE_ID, FULL_ENGINE_ID] {
            let entry = MODELS.iter().find(|m| m.id == id);
            assert!(
                entry.is_some_and(|m| !m.coding_specialist && !m.vision_captioner),
                "{id} must be a chat engine in the catalog"
            );
        }
    }

    #[test]
    fn every_catalog_model_has_a_legal_profile() {
        for model in MODELS {
            assert!(
                legal_profile(model.id).is_some(),
                "{} is missing a legal/governance classification",
                model.id
            );
        }
    }

    #[test]
    fn only_a_measured_engine_stops_thinking_by_itself() {
        let quiet: Vec<_> = MODELS.iter().filter(|m| !thinks_by_itself(m.filename)).map(|m| m.id).collect();
        assert_eq!(quiet, ["gemma4-e4b"]);
        assert!(thinks_by_itself("C:/models/an-engine-someone-brought.gguf"));
    }

    #[test]
    fn production_catalog_hides_missing_cdn_artifacts() {
        let statuses = build_model_statuses(Some("gemma4-e4b"));
        for unavailable in ["qwen25-vl-3b-action", "qwen25-vl-7b-action"] {
            if installed_path(MODELS.iter().find(|model| model.id == unavailable).unwrap())
                .is_none()
            {
                assert!(!statuses.iter().any(|status| status.id == unavailable));
            }
        }
        assert!(statuses.iter().any(|status| status.id == "gemma4-e4b"));
        assert!(statuses.iter().any(|status| status.id == "qwen3.5-4b"));
        assert!(statuses.iter().any(|status| status.id == "llama3.2-3b"));
    }

    /// A model added for people to try never becomes anybody's recommendation.
    #[test]
    fn a_model_picked_during_a_replacement_stays() {
        let after = |picked| after_replacing(picked, Some("old"), "new");
        assert_eq!(after(None), (true, true));
        assert_eq!(after(Some("new")), (true, true));
        assert_eq!(after(Some("third")), (false, true));
        // Back to the one being replaced: its file must still be there.
        assert_eq!(after(Some("old")), (false, false));
        // A newer file of the same model: the old file goes either way.
        assert_eq!(after_replacing(Some("same"), Some("same"), "same"), (true, true));
        assert_eq!(after_replacing(Some("third"), None, "same"), (false, true));
    }

    #[test]
    fn a_picture_file_another_installed_model_needs_is_kept() {
        let shared = MODELS
            .iter()
            .filter_map(|m| m.mmproj_filename)
            .find(|file| MODELS.iter().filter(|m| m.mmproj_filename == Some(*file)).count() > 1)
            .expect("two models share a picture file");
        let both: Vec<_> = MODELS.iter().filter(|m| m.mmproj_filename == Some(shared)).collect();
        let without = MODELS.iter().find(|m| m.mmproj_filename.is_none()).unwrap();
        assert_eq!(mmproj_only_for(both[0], without, |m| m.id == both[1].id), None);
        assert_eq!(mmproj_only_for(both[0], both[1], |_| false), None);
        // The one being replaced is still installed at that moment and does not count.
        assert_eq!(mmproj_only_for(both[0], without, |m| m.id == both[0].id), Some(shared));
        assert_eq!(mmproj_only_for(without, both[0], |_| false), None);
    }

    #[test]
    fn a_model_only_to_try_is_never_recommended() {
        assert!(MODELS.iter().any(only_to_try));
        for ram in 4..=256u64 {
            for vram in 0..=96u64 {
                for pick in [recommended_model_for_hw(ram, vram), recommended_coding_model_for_hw(ram, vram)]
                    .into_iter()
                    .chain(cpu_fast_moe_for_hw(ram, vram, 16))
                {
                    assert!(!only_to_try(pick), "{} was recommended for {ram} GB + {vram} GB", pick.id);
                }
            }
        }
        let first = MODELS.iter().position(only_to_try).unwrap();
        assert!(MODELS[first..].iter().all(only_to_try), "models to try stay at the end of the catalog");
    }

    #[test]
    fn coding_and_cpu_moe_recommendations_match_hardware_tiers() {
        // Laptops & 6 GB GPUs -> Qwen3.5 4B for coding
        assert_eq!(recommended_coding_model_for_hw(8, 0).id, "qwen3.5-4b");
        assert_eq!(recommended_coding_model_for_hw(16, 0).id, "qwen3.5-4b");
        assert_eq!(recommended_coding_model_for_hw(16, 5).id, "qwen3.5-4b");
        // 8 GB (effective 7) & 12 GB GPUs -> Qwen3.5 9B for coding
        assert_eq!(recommended_coding_model_for_hw(16, 7).id, "qwen3.5-9b");
        assert_eq!(recommended_coding_model_for_hw(32, 12).id, "qwen3.5-9b");
        // 16 GB & 24 GB GPUs -> Qwen 4 35B MoE for coding
        assert_eq!(recommended_coding_model_for_hw(32, 16).id, "qwen4-35b-a3b");
        assert_eq!(recommended_coding_model_for_hw(64, 24).id, "qwen4-35b-a3b");

        // Fast CPU MoE only surfaced on modern multi-core CPU-only PCs (12+ GB RAM, >= 8 threads)
        assert_eq!(cpu_fast_moe_for_hw(16, 0, 14).map(|m| m.id), Some("lfm2.5-8b-a1b"));
        assert_eq!(cpu_fast_moe_for_hw(8, 0, 14).map(|m| m.id), None);
        assert_eq!(cpu_fast_moe_for_hw(16, 0, 4).map(|m| m.id), None);
        assert_eq!(cpu_fast_moe_for_hw(16, 8, 16).map(|m| m.id), None);
    }

    #[test]
    fn fallback_chat_adapters_cover_every_catalog_family() {
        let history = vec![("assistant".to_string(), "Earlier answer".to_string())];

        let gemma = render_chat_prompt(None, "gemma-4-E4B-it.gguf", "System", &history, "User")
            .expect("Gemma adapter");
        assert!(gemma.starts_with("<|turn>system\n"));
        assert!(gemma.ends_with("<|turn>model\n"));

        let llama = render_chat_prompt(None, "Llama-3.2-3B.gguf", "System", &history, "User")
            .expect("Llama adapter");
        assert!(llama.starts_with("<|start_header_id|>system<|end_header_id|>"));
        assert!(llama.ends_with("<|start_header_id|>assistant<|end_header_id|>\n\n"));

        let phi = render_chat_prompt(None, "Phi-4-mini.gguf", "System", &history, "User")
            .expect("Phi adapter");
        assert!(phi.starts_with("<|system|>\n"));
        assert!(phi.ends_with("<|assistant|>\n"));

        let qwen = render_chat_prompt(None, "Qwen3.5-4B.gguf", "System", &history, "User")
            .expect("ChatML adapter");
        assert!(qwen.starts_with("<|im_start|>system\n"));
        assert!(qwen.ends_with("<|im_start|>assistant\n"));

        let file = "Muse-Glimmer-1.5-30B-UD-Q4_K_XL.gguf";
        let muse = render_chat_prompt(None, file, "System", &history, "User").expect("Muse adapter");
        assert!(muse.starts_with("<|start|>system<|message|>System<|eot|>"));
        assert!(muse.contains("<|start|>assistant to=user<|message|>Earlier answer<|eot|>"));
        assert!(muse.ends_with("<|start|>user<|message|>User<|eot|><|start|>assistant"));
        // The engine chooses whom to write to, unless the prompt does; a cut-off answer goes on inside its message.
        assert_eq!(answer_address(None, file, &muse), " to=user<|message|>");
        assert_eq!(answer_address(None, file, "<|start|>assistant to=user<|message|>Half"), "");
        assert_eq!(answer_address(None, "gpt-oss-20b-MXFP4.gguf", "<|start|>assistant"), "");
        assert!(render_continuation_prompt(file, "S", "U", "Half").ends_with("<|start|>assistant to=user<|message|>Half"));
    }

    #[test]
    fn distribution_notices_cover_restricted_model_families() {
        let notice = include_str!("../../licenses/NOTICE.txt");
        let llama_31 = include_str!("../../licenses/Llama-3.1-LICENSE.txt");
        let llama_32 = include_str!("../../licenses/Llama-3.2-LICENSE.txt");
        let lfm = include_str!("../../licenses/LFM-Open-License-1.0.txt");

        assert!(notice.contains("Built with Llama"));
        assert!(notice.contains("Llama 3.1 is licensed under"));
        assert!(notice.contains("Llama 3.2 is licensed under"));
        assert!(llama_31.contains("LLAMA 3.1 COMMUNITY LICENSE AGREEMENT"));
        assert!(llama_32.contains("LLAMA 3.2 COMMUNITY LICENSE AGREEMENT"));
        assert!(lfm.contains("Threshold\" shall mean annual revenue of 10 million"));
    }
}
