use std::sync::OnceLock;

use anyhow::{Context, Result};
use llama_cpp_2::{
    llama_backend::LlamaBackend,
    model::{params::LlamaModelParams, LlamaModel},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccelerationMode {
    Cpu,
    Vulkan,
    Metal,
}

impl AccelerationMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Vulkan => crate::engine_backends::gpu_engine()
                .map_or("Vulkan", crate::engine_backends::GpuEngine::label),
            Self::Metal => "Metal",
        }
    }
}

/// Drops a cached resident `LlamaContext` strictly before `LoadedLlama::model`
/// is freed (Rust drops struct fields in declaration order), scoped to this
/// exact `llama_model*` identity key so dropping side copies (benchmarks,
/// vision checks) never evicts the main chat model's warm KV context.
struct ResidentDropGuard(usize);

impl Drop for ResidentDropGuard {
    fn drop(&mut self) {
        crate::inference::drop_resident_context_for_model(self.0);
    }
}

pub struct LoadedLlama {
    _resident_guard: ResidentDropGuard,
    pub backend: &'static LlamaBackend,
    pub model: LlamaModel,
    pub acceleration: AccelerationMode,
}

static LLAMA_BACKEND: OnceLock<std::result::Result<LlamaBackend, String>> = OnceLock::new();

/// The one llama.cpp backend, for other models that live beside the engine
/// (the embedding router).
pub fn shared_backend() -> Result<&'static LlamaBackend> {
    backend()
}

fn backend() -> Result<&'static LlamaBackend> {
    LLAMA_BACKEND
        .get_or_init(|| {
            crate::engine_backends::ensure_loaded();
            LlamaBackend::init()
                .context("Failed to initialize llama.cpp")
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| anyhow::anyhow!(e.clone()))
}

pub fn build_supports_vulkan() -> bool {
    cfg!(feature = "vulkan")
}

/// Set when generation failed inside the GPU. The card was judged big enough
/// and was not: rather than hand the same failure to every following message,
/// the rest of this run stays on the processor — slower, and it answers.
/// Cleared by restarting GreenCube, because the next start measures again.
static GPU_OFFLOAD_DISABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Set with it: the resident copy is the one that failed, so it has to be
/// loaded again before the next answer — this time on the processor.
static GPU_RELOAD_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn disable_gpu_offload() {
    GPU_OFFLOAD_DISABLED.store(true, std::sync::atomic::Ordering::Relaxed);
    GPU_RELOAD_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// True once, for whoever loads next.
pub fn take_gpu_reload_pending() -> bool {
    GPU_RELOAD_PENDING.swap(false, std::sync::atomic::Ordering::Relaxed)
}

pub fn gpu_offload_disabled() -> bool {
    GPU_OFFLOAD_DISABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Unlike Vulkan, Metal needs no opt-in feature: every macOS build has it (see
/// the target dependency in Cargo.toml), so this is simply "are we on a Mac".
pub fn build_supports_metal() -> bool {
    cfg!(target_os = "macos")
}

/// Pre-flight before ANY GGUF load: refuse gracefully when memory is clearly
/// insufficient. A failed allocation deep inside ggml ABORTS the process
/// (uncatchable — the app just vanishes), so the only safe place to fail is
/// before we call into it. mmap gives slack (weights page in lazily), so we
/// require headroom for roughly half the weights plus a working-set floor for
/// context/compute buffers rather than the full file size. Car-level: this
/// guards every engine on every path (chat, vision, benchmark, agent).
fn preflight_memory(path: &str, tell_user: bool) -> Result<()> {
    let file_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if file_bytes == 0 {
        return Ok(()); // size unknown — let the loader report its own error
    }

    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    // NOT sys.available_memory() — that reads as ~0 on macOS however much is
    // actually free. See hardware::available_memory_bytes. On Windows, what
    // the system can still promise: see hardware::load_headroom_bytes.
    let avail = crate::hardware::load_headroom_bytes(&sys);

    const WORKSPACE_BYTES: u64 = 1_200 * 1024 * 1024; // ctx + compute buffers
    let needed = file_bytes / 2 + WORKSPACE_BYTES;

    let physical = crate::hardware::available_memory_bytes(&sys);
    // Only an engine the person chose: the speed test's own copy warned
    // about "Gemma 4 E4B" while they were on E2B (2026-10-29).
    if tell_user && physical < file_bytes && avail >= needed {
        note_low_memory(path, physical, file_bytes + WORKSPACE_BYTES);
    }
    if physical < needed && avail >= needed {
        log::warn!(
            "Low free memory ({} MB free, ~{} MB wanted): loading anyway; answers will be slower until other apps close",
            physical / 1_048_576,
            needed / 1_048_576
        );
    }
    if avail < needed {
        let gb = |b: u64| (b as f64) / (1024.0 * 1024.0 * 1024.0);
        anyhow::bail!(
            "Not enough free memory to load this model right now (~{:.1} GB free, ~{:.1} GB needed). \
             Close some other apps and try again, or pick a smaller model in Settings.",
            gb(avail),
            gb(needed)
        );
    }
    Ok(())
}

/// Whether an engine is too big to load unasked: far more file than memory free.
/// Nobody has sent a message yet, so waiting costs one slower first answer, and
/// loading took a 15.5 GB PC to 5 MB free with Mellum saved and 3.9 GB free
/// (robot, 2026-10-30).
const fn too_big_to_load_unasked(free: u64, file_bytes: u64) -> bool {
    free < file_bytes / 5 * 4
}

/// The launch check: says so to the person, who can switch to a smaller engine
/// or send a message and load this one anyway.
pub(crate) fn hold_back_at_launch(path: &str) -> bool {
    let file_bytes = std::fs::metadata(path).map_or(0, |m| m.len());
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let free = crate::hardware::available_memory_bytes(&sys);
    if !too_big_to_load_unasked(free, file_bytes) {
        return false;
    }
    note_low_memory(path, free, file_bytes);
    true
}

/// An engine bigger than the memory free when it loaded. It still loads (the
/// rest is paged), and the person is told it may be slow or stop and that a
/// smaller engine is a switch away (Hector, 2026-10-28): Mellum (7.7 GB)
/// loaded with about 6 GB free beside a browser and an editor, and the app
/// closed by itself halfway through a Code tab build (robot, 2026-10-28).
#[derive(Clone, serde::Serialize)]
pub struct LowMemory {
    pub engine: String,
    pub free_gb: f32,
    pub needed_gb: f32,
}

static LOW_MEMORY: std::sync::Mutex<Option<LowMemory>> = std::sync::Mutex::new(None);

fn note_low_memory(path: &str, free: u64, needed: u64) {
    let file = std::path::Path::new(path).file_name().and_then(|f| f.to_str()).unwrap_or(path);
    let engine = crate::models::lookup_by_filename(file).map_or_else(|| file.trim_end_matches(".gguf").to_string(), |m| m.display_name.to_string());
    let gb = |b: u64| ((b as f64) / (1024.0 * 1024.0 * 1024.0) * 10.0).round() as f32 / 10.0;
    let note = LowMemory { engine, free_gb: gb(free), needed_gb: gb(needed) };
    log::warn!("{} is bigger than the memory free ({} GB free, ~{} GB needed): told the user", note.engine, note.free_gb, note.needed_gb);
    if let Ok(mut slot) = LOW_MEMORY.lock() {
        *slot = Some(note.clone());
    }
    crate::commands::emit_to_app("low-memory", note);
}

/// The last warning not yet shown: an engine loaded at startup warns before
/// the window listens.
pub fn take_low_memory() -> Option<LowMemory> {
    LOW_MEMORY.lock().ok()?.take()
}

/// Comfortable VRAM safety margin (1.5 GiB): leaves room for KV growth, compute
/// spikes, vision projector, and (when roomy) the MTP speculative drafter.
pub(crate) const IDEAL_MARGIN_BYTES: usize = 1_536 * 1024 * 1024;

/// Tighter VRAM safety margin (768 MiB) used by Rung 3 when keeping every layer
/// on the GPU is worth trading away the extra buffer and disabling GPU MTP.
pub(crate) const TIGHT_MARGIN_BYTES: usize = 768 * 1024 * 1024;

/// The conversation window every rung asks for before giving up a layer. It has
/// to hold the app's instructions, the chat and the reply; 4,096 loses the start
/// of a chat after a few exchanges.
pub(crate) const GOOD_FIT_CONTEXT: u32 = 8_192;

/// The smallest window accepted, and only when it is what keeps every layer on
/// the card (see `FitWindow::LastResort`).
pub(crate) const MIN_FIT_CONTEXT: u32 = 4_096;

/// Minimum fitted context window on Rung 2 (Q8_0 KV + 1536 MiB margin) required
/// before allowing the MTP speculative drafter on GPU.
pub(crate) const RUNG2_GPU_MTP_MIN_CTX: u32 = 8_192;

/// Maximum MTP drafter + runtime compute overhead allowed on GPU under the
/// 1536 MiB margin so at least `TIGHT_MARGIN_BYTES` (768 MiB) of VRAM headroom
/// remains free after loading the drafter and its scratch/compute buffers.
pub(crate) const RUNG2_GPU_MTP_MAX_BYTES: u64 = (IDEAL_MARGIN_BYTES - TIGHT_MARGIN_BYTES) as u64;

/// Conservative VRAM allowance for the MTP draft context's own compute/scratch
/// buffers on top of the drafter GGUF weights.
pub(crate) const MTP_RUNTIME_OVERHEAD_BYTES: u64 = 256 * 1024 * 1024;

/// Maximum context window allowed on Rung 4 (partial offload on a dedicated GPU)
/// so a VRAM-starved card never inflates KV cache to 32k from system RAM.
pub(crate) const PARTIAL_OFFLOAD_MAX_WINDOW: u32 = 8_192;

/// Which KV cache precision the Auto-Fit Ladder selected for the loaded model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum FitKvMode {
    /// No ladder override (before load, CPU-only load, or Rung 1 default on
    /// non-AMD-Vulkan hardware where `inference.rs` applies its hardware policy).
    Auto = 0,
    /// F16 KV cache (preferred on discrete AMD Vulkan when VRAM fits).
    F16 = 1,
    /// Quantized Q8_0 KV cache + Flash Attention ON (locked by Rung 2, Rung 3b,
    /// or Rung 4 when Q8_0 achieved the winning fit).
    Q8_0 = 2,
}

impl FitKvMode {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::F16,
            2 => Self::Q8_0,
            _ => Self::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::F16 => "F16",
            Self::Q8_0 => "Q8_0",
        }
    }
}

/// Which rung of the 4-rung Auto-Fit Ladder won for the currently loaded model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum FitRung {
    /// No GPU fit active (before load, CPU-only load, or manual experiment override).
    None = 0,
    /// Rung 1 (ideal): all layers on GPU, preferred KV, 1536 MiB margin, GPU MTP allowed.
    Rung1Ideal = 1,
    /// Rung 2 (quantize KV): all layers on GPU, Q8_0 KV + FA ON, 1536 MiB margin.
    Rung2QuantizedKv = 2,
    /// Rung 3 (tighter margin): all layers on GPU, 768 MiB margin (F16 or Q8_0), MTP off GPU.
    Rung3TightMargin = 3,
    /// Rung 4 (honest partial offload): max GPU layers, MTP off GPU, card-capped context.
    Rung4PartialOffload = 4,
}

impl FitRung {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Rung1Ideal,
            2 => Self::Rung2QuantizedKv,
            3 => Self::Rung3TightMargin,
            4 => Self::Rung4PartialOffload,
            _ => Self::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Rung1Ideal => "Rung 1 (ideal: preferred KV, 1536 MiB margin)",
            Self::Rung2QuantizedKv => "Rung 2 (quantized Q8_0 KV, 1536 MiB margin)",
            Self::Rung3TightMargin => "Rung 3 (tighter 768 MiB margin, MTP off GPU)",
            Self::Rung4PartialOffload => "Rung 4 (partial offload, MTP off GPU, capped context)",
        }
    }
}

/// Snapshot of the Auto-Fit Ladder decision for the currently loaded model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FitDecision {
    pub rung: FitRung,
    pub kv_mode: FitKvMode,
    pub margin_mib: u32,
    pub gpu_mtp_allowed: bool,
    pub fit_window: u32,
}

/// How many of the engine's layers ended up on the graphics card, and how many
/// there are in total. `(0, n)` means the card is unused.
static GPU_LAYERS_IN_USE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static GPU_LAYERS_TOTAL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The largest window the fit found room for on the card beside the offloaded
/// layers (0: none known). See `window_on_card`.
static FIT_WINDOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Whether the card in use has memory of its own (not a built-in chip that
/// borrows system RAM), decided at load.
static DEDICATED_CARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Auto-Fit Ladder decision state for the resident model, read by `inference.rs`.
static FIT_KV_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static FIT_RUNG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static FIT_MARGIN_MIB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static GPU_MTP_ALLOWED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static AUTO_MOE_CACHE_FIT_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static AUTO_MOE_CACHE_MIB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn auto_moe_cache_mib() -> u32 {
    AUTO_MOE_CACHE_MIB.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn moe_cache_fit_enabled() -> bool {
    std::env::var("GREENCUBE_MOE_CACHE_FIT")
        .is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
}

/// Pure VRAM budget formula for the dynamic LRFU MoE expert cache when routed
/// experts are pinned to host RAM (`-cmoe`) on a discrete GPU.
fn compute_auto_moe_cache_mib(free_vram_mib: u64, reserve_mib: u64) -> u32 {
    const MIN_CACHE_MIB: u64 = 256;
    const MAX_CACHE_MIB: u64 = 12_288;
    if free_vram_mib < reserve_mib.saturating_add(MIN_CACHE_MIB) {
        return 0;
    }
    (free_vram_mib - reserve_mib).clamp(MIN_CACHE_MIB, MAX_CACHE_MIB) as u32
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn size_auto_moe_cache_after_load(model_path: &str) {
    use std::sync::atomic::Ordering::Relaxed;
    if !AUTO_MOE_CACHE_FIT_ACTIVE.load(Relaxed) {
        return;
    }
    let free_vram_bytes: u64 = llama_cpp_2::list_llama_ggml_backend_devices()
        .into_iter()
        .filter(|d| d.device_type == llama_cpp_2::LlamaBackendDeviceType::Gpu)
        .map(|d| d.memory_free as u64)
        .sum();
    let free_vram_mib = free_vram_bytes / (1024 * 1024);
    // Reserve ~2.5 GiB for KV cache + compute buffers + 1 GiB safety margin
    // (plus drafter weights if a discrete-GPU speculative companion is allowed).
    let mut reserve_mib: u64 = 2_560;
    if gpu_mtp_allowed() {
        let drafter_mib = crate::inference::speculative_companion_path(model_path, true)
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len() / (1024 * 1024))
            .unwrap_or(0);
        if drafter_mib > 0 {
            reserve_mib = reserve_mib.saturating_add(drafter_mib + 256);
        }
    }
    let cache_mib = compute_auto_moe_cache_mib(free_vram_mib, reserve_mib);
    AUTO_MOE_CACHE_MIB.store(cache_mib, Relaxed);
    log::info!(
        "Auto MoE expert cache: {cache_mib} MiB (free VRAM after load: {free_vram_mib} MiB, reserved: {reserve_mib} MiB)"
    );
}

pub fn fit_kv_mode() -> FitKvMode {
    FitKvMode::from_u8(FIT_KV_MODE.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn fit_rung() -> FitRung {
    FitRung::from_u8(FIT_RUNG.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn fit_margin_mib() -> u32 {
    FIT_MARGIN_MIB.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn gpu_mtp_allowed() -> bool {
    GPU_MTP_ALLOWED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn fit_decision() -> FitDecision {
    use std::sync::atomic::Ordering::Relaxed;
    FitDecision {
        rung: FitRung::from_u8(FIT_RUNG.load(Relaxed)),
        kv_mode: FitKvMode::from_u8(FIT_KV_MODE.load(Relaxed)),
        margin_mib: FIT_MARGIN_MIB.load(Relaxed),
        gpu_mtp_allowed: GPU_MTP_ALLOWED.load(Relaxed),
        fit_window: FIT_WINDOW.load(Relaxed),
    }
}

fn reset_fit_state(allow_gpu_mtp: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    *RAM_COST.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    EXPERTS_IN_MEMORY.store(false, Relaxed);
    FIT_WINDOW.store(0, Relaxed);
    FIT_KV_MODE.store(FitKvMode::Auto as u8, Relaxed);
    FIT_RUNG.store(FitRung::None as u8, Relaxed);
    FIT_MARGIN_MIB.store(0, Relaxed);
    GPU_MTP_ALLOWED.store(allow_gpu_mtp, Relaxed);
    AUTO_MOE_CACHE_FIT_ACTIVE.store(false, Relaxed);
    AUTO_MOE_CACHE_MIB.store(0, Relaxed);
}

#[allow(dead_code)]
fn store_fit_decision(
    rung: FitRung,
    kv_mode: FitKvMode,
    margin_bytes: usize,
    gpu_mtp_allowed: bool,
    fit_window: u32,
    experts_in_memory: bool,
) {
    use std::sync::atomic::Ordering::Relaxed;
    FIT_RUNG.store(rung as u8, Relaxed);
    FIT_KV_MODE.store(kv_mode as u8, Relaxed);
    FIT_MARGIN_MIB.store((margin_bytes / (1024 * 1024)) as u32, Relaxed);
    GPU_MTP_ALLOWED.store(gpu_mtp_allowed, Relaxed);
    FIT_WINDOW.store(fit_window, Relaxed);
    EXPERTS_IN_MEMORY.store(experts_in_memory, Relaxed);
}

/// The last load found no room on the card, for one layer or for a conversation
/// beside the engine, and went to the processor.
static NO_ROOM_ON_CARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn no_room_on_card() -> bool {
    NO_ROOM_ON_CARD.load(std::sync::atomic::Ordering::Relaxed)
}

/// True when the resident engine is split across a dedicated GPU and CPU
/// (`0 < on_card < total`).
pub fn is_partial_gpu_offload() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let total = GPU_LAYERS_TOTAL.load(Relaxed);
    let on_card = GPU_LAYERS_IN_USE.load(Relaxed);
    DEDICATED_CARD.load(Relaxed) && total > 0 && on_card > 0 && on_card < total
}

/// Pure core of `window_on_card()` for unit testing.
///
/// - Full offload on a dedicated card (`on_card >= total`): returns `fit_window`
///   unchanged (so an 8 GB card with 5 GB free RAM still gets its full card window).
/// - Partial offload on a dedicated card (`0 < on_card < total`): the offloaded
///   layers' KV cache STILL lives in VRAM, so returning `None` caused callers to
///   fall back to 48 GB system RAM and allocate a 32,768-token F16 KV cache on a
///   VRAM-starved card! Cap to `fit_window.min(PARTIAL_OFFLOAD_MAX_WINDOW)` (or
///   `MIN_FIT_CONTEXT` if Rung 4 ran with an unknown fit window).
/// - Integrated GPU, CPU-only (`on_card == 0`), or nothing loaded (`total == 0`):
///   returns `None` so system RAM decides.
fn card_window_for(
    dedicated_card: bool,
    fit_window: u32,
    on_card: u32,
    total: u32,
    rung: FitRung,
) -> Option<u32> {
    if !dedicated_card || total == 0 || on_card == 0 {
        return None;
    }
    if on_card >= total {
        (fit_window > 0).then_some(fit_window)
    } else if fit_window > 0 {
        Some(fit_window.min(PARTIAL_OFFLOAD_MAX_WINDOW))
    } else if rung == FitRung::Rung4PartialOffload {
        Some(MIN_FIT_CONTEXT)
    } else {
        None
    }
}

/// When the engine runs on a card with dedicated VRAM, the offloaded layers'
/// conversation memory lives on that card, so the card caps the window rather
/// than system RAM. For full offload (`on_card >= total`) the full `fit_window`
/// applies; for partial offload (`0 < on_card < total`) the window is capped to
/// `fit_window.min(PARTIAL_OFFLOAD_MAX_WINDOW)` so a VRAM-starved card never
/// blows context back up to 32,768 tokens from system RAM. `None` for a built-in
/// chip or processor-only load.
pub fn window_on_card() -> Option<u32> {
    use std::sync::atomic::Ordering::Relaxed;
    // Experiments only: act as a small card whose fit left this window (a 4 GB
    // card gave Mellum 4,096, 2026-10-20), on a machine without one. Unset in
    // the app.
    if let Some(window) = std::env::var("GREENCUBE_CARD_WINDOW").ok().and_then(|v| v.trim().parse().ok()) {
        return Some(window);
    }
    card_window_for(
        DEDICATED_CARD.load(Relaxed),
        FIT_WINDOW.load(Relaxed),
        GPU_LAYERS_IN_USE.load(Relaxed),
        GPU_LAYERS_TOTAL.load(Relaxed),
        FitRung::from_u8(FIT_RUNG.load(Relaxed)),
    )
}

/// True when the fit kept a mixture-of-experts engine's expert tensors in
/// system memory so the rest could live on the card.
static EXPERTS_IN_MEMORY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// For the "what your computer can do" screen, and for reading a log at a
/// glance: is this engine running its expert parts from memory?
pub fn experts_run_from_memory() -> bool {
    EXPERTS_IN_MEMORY.load(std::sync::atomic::Ordering::Relaxed)
}

/// The fitter's answer as a layer count. llama.cpp writes -1 for "every
/// layer" — a whole engine that fits. Read with `.max(0)` that became 0, so
/// every engine that fitted COMPLETELY was sent to the processor: the fitter
/// logged "offloaded 36/36 layers" and GreenCube "Fitted 0 layers … Skipping
/// Vulkan" (0.1.41, laptop Intel graphics; found 2026-09-29). u32::MAX stands
/// for "all"; the loader turns it into the real count once the model is open.
fn fitted_layer_count(n_gpu_layers: i32) -> u32 {
    if n_gpu_layers < 0 {
        u32::MAX
    } else {
        n_gpu_layers as u32
    }
}

/// How many of an engine's `total` layers (`n_layer()`) a load with this
/// `n_gpu_layers` puts on the card. llama.cpp fills the card from the last
/// layer back, and its count also holds the output layer (on the card from 1
/// up) and any drafting blocks kept after the main ones, which `n_layer()`
/// leaves out. So 35 for a 35-layer engine leaves the first layer on the
/// processor; all of them take 36. u32::MAX is "all".
fn layers_on_card(n_gpu_layers: u32, total: u32, drafting_blocks: u32) -> u32 {
    if n_gpu_layers == u32::MAX {
        return total;
    }
    n_gpu_layers.saturating_sub(1).saturating_sub(drafting_blocks).min(total)
}

/// GREENCUBE_GPU_LAYERS, for experiments: how many layers to put on the card,
/// bypassing the fitter. Unset in the app.
#[allow(dead_code)]
fn forced_gpu_layers() -> Option<u32> {
    std::env::var("GREENCUBE_GPU_LAYERS").ok()?.trim().parse().ok()
}

fn remember_gpu_layers(fitted: (u32, u32)) {
    GPU_LAYERS_IN_USE.store(fitted.0, std::sync::atomic::Ordering::Relaxed);
    GPU_LAYERS_TOTAL.store(fitted.1, std::sync::atomic::Ordering::Relaxed);
}

/// For the "what your computer can do" screen: "28 of 34 layers on your
/// graphics card". None when nothing has been loaded yet.
pub fn gpu_layers_in_use() -> Option<(u32, u32)> {
    let total = GPU_LAYERS_TOTAL.load(std::sync::atomic::Ordering::Relaxed);
    (total > 0).then(|| (GPU_LAYERS_IN_USE.load(std::sync::atomic::Ordering::Relaxed), total))
}

/// What the Auto-Fit Ladder needs to know about an engine before loading it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GgufHeader {
    /// Decides whether Q8_0 KV is tried (matching `inference::model_supports_quantized_kv`).
    architecture: String,
    /// Layers in the file, to tell "every layer fits" from "most do" when
    /// `fit_params` answers with a count. None if the file does not say.
    block_count: Option<u32>,
}

/// Read the engine's architecture and layer count straight from a GGUF v2/v3
/// file header (<0.1 ms, no llama.cpp load).
#[allow(dead_code)]
fn gguf_header(path: &str) -> Option<GgufHeader> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    gguf_header_from_reader(&mut reader)
}

fn gguf_header_from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Option<GgufHeader> {
    use std::io::SeekFrom;

    fn read_u32<R: std::io::Read>(r: &mut R) -> Option<u32> {
        let mut buf = [0u8; 4];
        r.read_exact(&mut buf).ok()?;
        Some(u32::from_le_bytes(buf))
    }

    fn read_u64<R: std::io::Read>(r: &mut R) -> Option<u64> {
        let mut buf = [0u8; 8];
        r.read_exact(&mut buf).ok()?;
        Some(u64::from_le_bytes(buf))
    }

    fn read_string<R: std::io::Read>(r: &mut R, max_len: usize) -> Option<String> {
        let len = usize::try_from(read_u64(r)?).ok()?;
        if len > max_len {
            return None;
        }
        let mut buf = vec![0u8; len];
        r.read_exact(&mut buf).ok()?;
        String::from_utf8(buf).ok()
    }

    fn skip_scalar_bytes(val_type: u32) -> Option<u64> {
        match val_type {
            0 | 1 | 7 => Some(1),  // UINT8, INT8, BOOL
            2 | 3 => Some(2),      // UINT16, INT16
            4 | 5 | 6 => Some(4),  // UINT32, INT32, FLOAT32
            10 | 11 | 12 => Some(8), // UINT64, INT64, FLOAT64
            _ => None,
        }
    }

    fn skip_value<R: std::io::Read + std::io::Seek>(r: &mut R, val_type: u32, depth: u8) -> Option<()> {
        if depth > 4 {
            return None;
        }
        if let Some(n) = skip_scalar_bytes(val_type) {
            r.seek(SeekFrom::Current(i64::try_from(n).ok()?)).ok()?;
            return Some(());
        }
        match val_type {
            8 => {
                // GGUF_TYPE_STRING
                let len = i64::try_from(read_u64(r)?).ok()?;
                r.seek(SeekFrom::Current(len)).ok()?;
                Some(())
            }
            9 => {
                // GGUF_TYPE_ARRAY
                let elem_type = read_u32(r)?;
                let count = read_u64(r)?;
                if let Some(elem_size) = skip_scalar_bytes(elem_type) {
                    let bytes = elem_size.checked_mul(count)?;
                    r.seek(SeekFrom::Current(i64::try_from(bytes).ok()?)).ok()?;
                    return Some(());
                }
                // Guard against corrupt huge non-scalar arrays while still
                // covering large vocabularies (e.g. Gemma 4's 262,144 tokens)
                // if tokenizer metadata precedes `general.architecture`.
                if count > 1_000_000 {
                    return None;
                }
                for _ in 0..count {
                    skip_value(r, elem_type, depth + 1)?;
                }
                Some(())
            }
            _ => None,
        }
    }

    let mut magic = [0u8; 4];
    reader.read_exact(&mut magic).ok()?;
    if &magic != b"GGUF" {
        return None;
    }
    let version = read_u32(reader)?;
    if !(2..=3).contains(&version) {
        return None;
    }
    let _tensor_count = read_u64(reader)?;
    let kv_count = read_u64(reader)?.min(4_096);

    let mut entries = 0..kv_count;
    let mut architecture = None;
    for _ in entries.by_ref() {
        let key = read_string(reader, 1_024)?;
        let val_type = read_u32(reader)?;
        if key == "general.architecture" && val_type == 8 {
            architecture = Some(read_string(reader, 256)?);
            break;
        }
        skip_value(reader, val_type, 0)?;
    }
    let architecture = architecture?;

    // The layer count sits among the architecture's own keys, before the word
    // list. Not finding it is fine, so nothing from here on fails the read.
    let block_count_key = format!("{architecture}.block_count");
    let mut block_count = None;
    for _ in entries {
        let Some(key) = read_string(reader, 1_024) else { break };
        let Some(val_type) = read_u32(reader) else { break };
        if key == block_count_key && val_type == 4 {
            block_count = read_u32(reader);
            break;
        }
        if key.starts_with("tokenizer.") || skip_value(reader, val_type, 0).is_none() {
            break;
        }
    }
    Some(GgufHeader { architecture, block_count })
}

/// Whether a projector (mmproj) file can hear: its header carries
/// `clip.has_audio_encoder = true`. Read from the file, so it holds for any
/// engine a person brings, not only the catalog. False when unsure.
pub fn projector_hears(path: &std::path::Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    projector_hears_from_reader(&mut std::io::BufReader::new(file)).unwrap_or(false)
}

fn projector_hears_from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Option<bool> {
    let mut magic = [0u8; 4];
    reader.read_exact(&mut magic).ok()?;
    if &magic != b"GGUF" {
        return None;
    }
    let mut word = [0u8; 4];
    reader.read_exact(&mut word).ok()?;
    if !(2..=3).contains(&u32::from_le_bytes(word)) {
        return None;
    }
    let mut long = [0u8; 8];
    reader.read_exact(&mut long).ok()?; // tensor count
    reader.read_exact(&mut long).ok()?;
    let kv_count = u64::from_le_bytes(long).min(4_096);
    for _ in 0..kv_count {
        reader.read_exact(&mut long).ok()?;
        let len = usize::try_from(u64::from_le_bytes(long)).ok()?;
        if len > 1_024 {
            return None;
        }
        let mut key = vec![0u8; len];
        reader.read_exact(&mut key).ok()?;
        reader.read_exact(&mut word).ok()?;
        let val_type = u32::from_le_bytes(word);
        if key == b"clip.has_audio_encoder" && val_type == 7 {
            let mut flag = [0u8; 1];
            reader.read_exact(&mut flag).ok()?;
            return Some(flag[0] != 0);
        }
        skip_gguf_value(reader, val_type, 0)?;
    }
    Some(false)
}

fn skip_gguf_value<R: std::io::Read + std::io::Seek>(r: &mut R, val_type: u32, depth: u8) -> Option<()> {
    use std::io::SeekFrom;
    let scalar = |t: u32| match t {
        0 | 1 | 7 => Some(1u64),
        2 | 3 => Some(2),
        4 | 5 | 6 => Some(4),
        10 | 11 | 12 => Some(8),
        _ => None,
    };
    if depth > 4 {
        return None;
    }
    if let Some(n) = scalar(val_type) {
        r.seek(SeekFrom::Current(i64::try_from(n).ok()?)).ok()?;
        return Some(());
    }
    let mut long = [0u8; 8];
    match val_type {
        8 => {
            r.read_exact(&mut long).ok()?;
            r.seek(SeekFrom::Current(i64::try_from(u64::from_le_bytes(long)).ok()?)).ok()?;
            Some(())
        }
        9 => {
            let mut word = [0u8; 4];
            r.read_exact(&mut word).ok()?;
            let elem_type = u32::from_le_bytes(word);
            r.read_exact(&mut long).ok()?;
            let count = u64::from_le_bytes(long);
            if let Some(size) = scalar(elem_type) {
                r.seek(SeekFrom::Current(i64::try_from(size.checked_mul(count)?).ok()?)).ok()?;
                return Some(());
            }
            if count > 1_000_000 {
                return None;
            }
            for _ in 0..count {
                skip_gguf_value(r, elem_type, depth + 1)?;
            }
            Some(())
        }
        _ => None,
    }
}

#[allow(dead_code)]
fn header_supports_quantized_kv(header: Option<&GgufHeader>) -> bool {
    if std::env::var("GREENCUBE_KV").is_ok_and(|value| value.trim() == "f16") {
        return false;
    }
    // The fit is always for a graphics card, so the graphics-card list applies.
    header.is_some_and(|h| crate::inference::architecture_supports_quantized_kv(&h.architecture, true))
}

/// Single source of truth for discrete non-NVIDIA Vulkan detection (AMD RX
/// cards where F16 + Flash Attention OFF wins when dedicated VRAM fits).
pub(crate) fn is_discrete_amd_vulkan() -> bool {
    let is_cuda =
        crate::engine_backends::gpu_engine() == Some(crate::engine_backends::GpuEngine::Cuda);
    cfg!(feature = "vulkan")
        && !is_cuda
        && !crate::inference::graphics_is_integrated()
        && !crate::hardware::nvidia_adapter_present()
}

/// Whether Rung 1 itself should probe with quantized KV (Q8_0/Q4_0 + FA ON):
/// - Integrated GPUs sharing system RAM prefer Q8_0 (+48–57% faster, 2x ctx).
/// - Explicit `GREENCUBE_KV=q8|q8_q4|q4` asks for quantized KV from the start
///   so `fit_params` sizes the window for the KV type inference will actually use.
#[allow(dead_code)]
fn prefers_quantized_kv_for_path(allow_q8_kv: bool) -> bool {
    if !allow_q8_kv {
        return false;
    }
    let env_wants_q = std::env::var("GREENCUBE_KV")
        .ok()
        .is_some_and(|v| matches!(v.trim(), "q8" | "q8_q4" | "q4"));
    env_wants_q || crate::inference::graphics_is_integrated()
}

#[allow(dead_code)]
fn mtp_companion_size_bytes(model_path: &str) -> u64 {
    crate::inference::mtp_companion_path(model_path)
        .and_then(|p| std::fs::metadata(p).ok())
        .map_or(0, |m| m.len())
}

/// Which KV cache configuration a single Auto-Fit Ladder probe asks `fit_params` to size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum FitProbeKv {
    /// Preferred KV for this backend: F16 + FA OFF on discrete AMD Vulkan,
    /// llama.cpp default (F16 + FA AUTO) elsewhere.
    Preferred,
    /// Quantized Q8_0 KV cache (type_k = Q8_0, type_v = Q8_0, flash_attn = ENABLED).
    Q8_0,
}

/// How long a conversation a single probe asks the card to hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum FitWindow {
    /// As long as fits, never under `GOOD_FIT_CONTEXT`.
    Roomy,
    /// Exactly `GOOD_FIT_CONTEXT`: on a tight card the rest stays free instead
    /// of being filled with a longer window down to the margin.
    JustEnough,
    /// As low as `MIN_FIT_CONTEXT`, and only if every layer stays on the card.
    LastResort,
}

/// Parameters for a single `fit_params()` attempt inside the 4-rung Auto-Fit Ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct FitAttemptSpec {
    kv: FitProbeKv,
    margin_bytes: usize,
    window: FitWindow,
    /// Ask only whether every layer fits, not how many do: one or two pretend
    /// loads instead of five to ten. A "no" says nothing about the count.
    yes_or_no: bool,
}

/// Hardware and model capabilities steering the 4-rung Auto-Fit Ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FitLadderPolicy {
    /// True on discrete AMD Vulkan cards where F16 + FA OFF is measurably fastest.
    prefer_f16_amd_vulkan: bool,
    /// True when the GGUF architecture is verified safe for Q8_0 KV + FA ON
    /// (and not explicitly forced to F16 via `GREENCUBE_KV=f16`).
    allow_q8_kv: bool,
    /// True when Rung 1 itself should prefer quantized KV (integrated GPUs or
    /// explicit `GREENCUBE_KV=q8|q8_q4|q4` when `allow_q8_kv` is true).
    prefer_q8_kv: bool,
    /// Size of the companion MTP drafter file on disk (0 if none exists).
    mtp_companion_bytes: u64,
    /// The engine goes on one graphics device, so a rung can ask `fit_params`
    /// a quick yes or no (see `run_fit_ladder`).
    one_card: bool,
}

/// How many devices llama.cpp spreads an engine over, picked as it picks them
/// (`llama_model_load`, default selection): every remote (RPC) one, then the
/// graphics cards, one card listed by two backends (CUDA and Vulkan) counted
/// once by its id, and built-in graphics only when there is no card.
fn graphics_devices_in_use(devices: &[llama_cpp_2::LlamaBackendDevice]) -> usize {
    use llama_cpp_2::LlamaBackendDeviceType::{Gpu, IntegratedGpu};
    let mut remote = 0;
    let mut cards: Vec<&llama_cpp_2::LlamaBackendDevice> = Vec::new();
    let mut built_in: Vec<&llama_cpp_2::LlamaBackendDevice> = Vec::new();
    for device in devices {
        match device.device_type {
            Gpu if device.backend == "RPC" => remote += 1,
            Gpu => {
                let listed_already = device.device_id.is_some()
                    && cards.iter().any(|card| card.device_id == device.device_id);
                if !listed_already {
                    cards.push(device);
                }
            }
            // Built-in graphics that several backends see stays with the first.
            IntegratedGpu if built_in.last().map_or(true, |last| last.backend == device.backend) => {
                built_in.push(device);
            }
            _ => {}
        }
    }
    remote + if cards.is_empty() { built_in.len() } else { cards.len() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FitProbeError {
    /// No allocation fit within the requested margin; later rungs may still fit.
    NoFit,
    /// Hard failure (e.g. file unreadable or corrupt); abort the ladder immediately.
    HardError,
}

struct FitAttemptOutcome<P> {
    params: P,
    /// The whole engine is on the card(s): see `every_layer_on_card`.
    every_layer_on_card: bool,
    /// Raw `n_gpu_layers` from `fit_params()` (`< 0` means it changed nothing).
    raw_n_gpu_layers: i32,
    /// `fit.n_ctx` from `fit_params()` (`0` means the entire trained window fit).
    n_ctx: u32,
    /// True if `fit_params()` kept MoE routed experts in system RAM.
    experts_in_memory: bool,
    /// Count of `tensor_buft_overrides` applied by `fit_params()` (fewer = more on GPU).
    buft_override_count: usize,
}

struct FitLadderResult<P> {
    params: P,
    fitted_layers: u32,
    fit_window: u32,
    experts_in_memory: bool,
    buft_override_count: usize,
    rung: FitRung,
    kv_mode: FitKvMode,
    margin_bytes: usize,
    gpu_mtp_allowed: bool,
    winning_spec: FitAttemptSpec,
}

/// Cached Auto-Fit Ladder winner persisted across cold launches so repeat starts
/// verify the winning rung in a single probe instead of paying 2-8s of failed
/// earlier rungs. Automatically falls back to the full ladder if free VRAM drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct CachedFitHint {
    rung: FitRung,
    kv_mode: FitKvMode,
    spec: FitAttemptSpec,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct FitCacheKey {
    filename: String,
    file_size_bytes: u64,
    app_version: String,
    gpu_vram_gb: u64,
    free_ram_bucket_gb: u64,
    compact_swa: bool,
    kv_env: String,
    one_card: bool,
}

/// Re-probe the full ladder weekly even on unchanged hardware so a temporary
/// tighter-VRAM launch (e.g. a game open once) never locks the app on a lower rung.
const FIT_CACHE_TTL_SECS: u64 = 7 * 86_400;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CachedFitEntry {
    key: FitCacheKey,
    hint: CachedFitHint,
    #[serde(default)]
    saved_at_unix: u64,
}

fn fit_cache_now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn find_fresh_fit_hint(
    entries: &[CachedFitEntry],
    key: &FitCacheKey,
    now_unix: u64,
) -> Option<CachedFitHint> {
    entries.iter().find_map(|e| {
        if &e.key == key
            && e.saved_at_unix > 0
            && now_unix.saturating_sub(e.saved_at_unix) <= FIT_CACHE_TTL_SECS
        {
            Some(e.hint)
        } else {
            None
        }
    })
}

fn fit_cache_path() -> std::path::PathBuf {
    if cfg!(target_os = "windows") {
        crate::models::models_dir()
            .parent()
            .unwrap_or(&std::path::PathBuf::from("C:\\"))
            .join("greencube_benchmarks")
            .join("fit_ladder_cache.json")
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        std::path::PathBuf::from(home)
            .join(".greencube")
            .join("benchmarks")
            .join("fit_ladder_cache.json")
    }
}

fn build_fit_cache_key(path: &str, one_card: bool) -> Option<FitCacheKey> {
    let filename = std::path::Path::new(path).file_name()?.to_str()?.to_string();
    let file_size_bytes = std::fs::metadata(path).ok()?.len();
    let hw = crate::hardware::detect();
    // 2 GB buckets absorb normal OS jitter while invalidating on real memory drops.
    let free_ram_bucket_gb = hw.available_ram_gb / 2;
    let kv_env = std::env::var("GREENCUBE_KV")
        .unwrap_or_default()
        .trim()
        .to_string();
    Some(FitCacheKey {
        filename,
        file_size_bytes,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        gpu_vram_gb: hw.gpu_vram_gb,
        free_ram_bucket_gb,
        compact_swa: crate::inference::use_compact_swa(),
        kv_env,
        one_card,
    })
}

fn load_cached_fit_hint(key: &FitCacheKey) -> Option<CachedFitHint> {
    let raw = std::fs::read_to_string(fit_cache_path()).ok()?;
    let entries: Vec<CachedFitEntry> = serde_json::from_str(&raw).ok()?;
    find_fresh_fit_hint(&entries, key, fit_cache_now_unix())
}

fn save_cached_fit_hint(key: FitCacheKey, hint: CachedFitHint) {
    let path = fit_cache_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut entries: Vec<CachedFitEntry> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    entries.retain(|e| e.key != key);
    entries.push(CachedFitEntry {
        key,
        hint,
        saved_at_unix: fit_cache_now_unix(),
    });
    if entries.len() > 32 {
        let excess = entries.len() - 32;
        entries.drain(0..excess);
    }
    if let Ok(json) = serde_json::to_string_pretty(&entries) {
        let _ = std::fs::write(&path, json);
    }
}

fn normalize_fit_window(n_ctx: u32) -> u32 {
    if n_ctx == 0 {
        u32::MAX
    } else {
        n_ctx
    }
}

/// Whether `fit_params()` put the whole engine on the card(s).
///
/// One card: it leaves `n_gpu_layers` at -1. Two or more: once the window had to
/// shrink, it shares the layers out and answers with a count instead, even when
/// they all fit. Every layer plus the output one is `block_count + 1`. Any
/// override means part of a layer went to system memory.
fn every_layer_on_card(raw_n_gpu_layers: i32, buft_override_count: usize, block_count: Option<u32>) -> bool {
    buft_override_count == 0
        && match u32::try_from(raw_n_gpu_layers) {
            Err(_) => true,
            Ok(layers) => block_count.is_some_and(|blocks| layers > blocks),
        }
}

fn preferred_kv_mode(policy: FitLadderPolicy) -> FitKvMode {
    if policy.prefer_f16_amd_vulkan {
        FitKvMode::F16
    } else {
        FitKvMode::Auto
    }
}

fn rung1_probe_kv(policy: FitLadderPolicy) -> FitProbeKv {
    if policy.prefer_q8_kv && policy.allow_q8_kv {
        FitProbeKv::Q8_0
    } else {
        FitProbeKv::Preferred
    }
}

fn rung1_kv_mode(policy: FitLadderPolicy) -> FitKvMode {
    if policy.prefer_q8_kv && policy.allow_q8_kv {
        FitKvMode::Q8_0
    } else {
        preferred_kv_mode(policy)
    }
}

/// Allow the MTP drafter on GPU (on Rung 1 or Rung 2, both at 1536 MiB margin)
/// only when all experts sit on GPU, the fitted context is roomy (`>= 8192`),
/// and the drafter weights plus runtime compute overhead (`256 MiB`) still leave
/// `>= 768 MiB` of free VRAM headroom.
fn gpu_mtp_fits_headroom(
    fit_window: u32,
    experts_in_memory: bool,
    mtp_companion_bytes: u64,
) -> bool {
    !experts_in_memory
        && fit_window >= RUNG2_GPU_MTP_MIN_CTX
        && mtp_companion_bytes.saturating_add(MTP_RUNTIME_OVERHEAD_BYTES)
            <= RUNG2_GPU_MTP_MAX_BYTES
}

/// Required VRAM margin on Rung 1 to prove a companion drafter larger than 512 MiB
/// (for example Qwen 3.5 4B DFlash Q8_0 at 654 MiB) still fits alongside runtime
/// compute overhead (256 MiB) and 768 MiB of OS headroom. Returns `None` when the
/// drafter already fits inside `IDEAL_MARGIN_BYTES` or exceeds the 4 GiB sanity cap.
fn roomy_drafter_margin_bytes(mtp_companion_bytes: u64) -> Option<usize> {
    const MAX_DRAFTER_MARGIN_BYTES: u64 = 4 * 1024 * 1024 * 1024;
    if mtp_companion_bytes == 0 {
        return None;
    }
    let needed = mtp_companion_bytes.saturating_add(MTP_RUNTIME_OVERHEAD_BYTES);
    if needed <= RUNG2_GPU_MTP_MAX_BYTES {
        return None;
    }
    let total = (TIGHT_MARGIN_BYTES as u64).saturating_add(needed);
    (total <= MAX_DRAFTER_MARGIN_BYTES).then_some(total as usize)
}

/// Pure 4-rung Auto-Fit Ladder priority engine (all layers on GPU beats every
/// other knob by 3-6x):
/// - Rung 1 (ideal): hardware-preferred KV (Q8_0 on iGPU / `GREENCUBE_KV=q8`,
///   F16 + FA OFF on discrete AMD Vulkan, default elsewhere) + 1536 MiB margin;
///   GPU MTP allowed when fitted context & drafter size leave comfortable headroom.
/// - Rung 2 (quantize KV): Q8_0 KV + FA ON + 1536 MiB margin (when Rung 1 used
///   F16/default and fit > 0 layers); locks Q8_0 KV and gates GPU MTP on headroom.
/// - Rung 3 (tighter 768 MiB margin, GPU MTP forced OFF): tries Q8_0 KV for
///   Q8-safe models (avoids Windows WDDM VRAM eviction measured at 3 tok/s with
///   F16 @ 768 MiB), or preferred F16 KV for non-Q8 architectures. The window is
///   `GOOD_FIT_CONTEXT` and no longer, so the card keeps what is left; if one
///   layer still spills, a window down to `MIN_FIT_CONTEXT` is tried before
///   giving that layer up.
/// - Rung 4 (honest partial offload): keeps the max GPU layer count (and fewest
///   spilled MoE expert overrides) across attempts, forces MTP off GPU, and
///   relies on `window_on_card()`'s partial-offload cap.
///
/// Every rung but that last try asks for `GOOD_FIT_CONTEXT`: `fit_params` cuts
/// the window to the minimum it was given before it moves a single layer, so
/// the minimum is what a split engine always ends up with.
///
/// Counting how many layers fit is most of the time a load takes on a tight
/// card (7-10 s of pretend loads for Cube 2B on an Intel laptop, against 2-3 s
/// for a yes or no). With one card each rung only asks whether every layer
/// fits, and the layers are counted once, at the end, at Rung 3's settings,
/// which hold at least as many as any other rung. With two or more cards a "no"
/// can be wrong (`fit_params` only shares the layers out when it counts), so
/// every rung counts.
fn run_fit_ladder<P, F>(policy: FitLadderPolicy, mut probe: F) -> Option<FitLadderResult<P>>
where
    F: FnMut(FitAttemptSpec) -> std::result::Result<FitAttemptOutcome<P>, FitProbeError>,
{
    let quick = policy.one_card;
    let mut best_partial: Option<FitLadderResult<P>> = None;

    let mut consider_partial =
        |outcome: FitAttemptOutcome<P>, kv_mode: FitKvMode, margin_bytes: usize, spec: FitAttemptSpec| {
            let layers = fitted_layer_count(outcome.raw_n_gpu_layers);
            // 1 is the output layer alone (see `layers_on_card`): no real layer
            // on the card, and the processor is the better place for all of it.
            if layers < 2 {
                return;
            }
            let candidate = FitLadderResult {
                params: outcome.params,
                fitted_layers: layers,
                fit_window: normalize_fit_window(outcome.n_ctx),
                experts_in_memory: outcome.experts_in_memory,
                buft_override_count: outcome.buft_override_count,
                rung: FitRung::Rung4PartialOffload,
                kv_mode,
                margin_bytes,
                gpu_mtp_allowed: false,
                winning_spec: spec,
            };
            let replace = match &best_partial {
                None => true,
                Some(best) => {
                    // Maximize GPU-resident layers AND GPU-resident MoE experts first;
                    // tie-break by wider VRAM safety margin, larger fitted context,
                    // and lighter Q8_0 KV.
                    (
                        candidate.fitted_layers,
                        std::cmp::Reverse(candidate.buft_override_count),
                        candidate.margin_bytes,
                        candidate.fit_window,
                        candidate.kv_mode == FitKvMode::Q8_0,
                    ) > (
                        best.fitted_layers,
                        std::cmp::Reverse(best.buft_override_count),
                        best.margin_bytes,
                        best.fit_window,
                        best.kv_mode == FitKvMode::Q8_0,
                    )
                }
            };
            if replace {
                best_partial = Some(candidate);
            }
        };

    let pref_kv = preferred_kv_mode(policy);
    let r1_probe_kv = rung1_probe_kv(policy);
    let r1_kv_mode = rung1_kv_mode(policy);

    // ── Rung 1 (ideal): preferred KV + 1536 MiB margin ──
    let r1_spec = FitAttemptSpec {
        kv: r1_probe_kv,
        margin_bytes: IDEAL_MARGIN_BYTES,
        window: FitWindow::Roomy,
        yes_or_no: quick,
    };
    let r1_fitted_nothing = match probe(r1_spec) {
        Ok(outcome) => {
            if outcome.every_layer_on_card {
                let fit_window = normalize_fit_window(outcome.n_ctx);
                let mtp_ok = gpu_mtp_fits_headroom(
                    fit_window,
                    outcome.experts_in_memory,
                    policy.mtp_companion_bytes,
                );
                // Drafters > 512 MiB (e.g. Qwen 3.5 4B DFlash Q8_0 at 654 MiB) do not
                // fit inside the default 768 MiB headroom slice of Rung 1's 1536 MiB
                // margin. Verify with one quick Rung 1 probe at the exact margin needed
                // (`drafter + 256 MiB scratch + 768 MiB OS headroom`) so roomy cards
                // enable GPU DFlash while tight cards keep `gpu_mtp_allowed = false`.
                if !mtp_ok
                    && !outcome.experts_in_memory
                    && fit_window >= RUNG2_GPU_MTP_MIN_CTX
                {
                    if let Some(drafter_margin) = roomy_drafter_margin_bytes(policy.mtp_companion_bytes) {
                        let drafter_spec = FitAttemptSpec {
                            kv: r1_probe_kv,
                            margin_bytes: drafter_margin,
                            window: FitWindow::Roomy,
                            yes_or_no: quick,
                        };
                        if let Ok(d_out) = probe(drafter_spec) {
                            let d_window = normalize_fit_window(d_out.n_ctx);
                            if d_out.every_layer_on_card
                                && !d_out.experts_in_memory
                                && d_window >= RUNG2_GPU_MTP_MIN_CTX
                            {
                                return Some(FitLadderResult {
                                    params: d_out.params,
                                    fitted_layers: fitted_layer_count(d_out.raw_n_gpu_layers),
                                    fit_window: d_window,
                                    experts_in_memory: d_out.experts_in_memory,
                                    buft_override_count: d_out.buft_override_count,
                                    rung: FitRung::Rung1Ideal,
                                    kv_mode: r1_kv_mode,
                                    margin_bytes: drafter_margin,
                                    gpu_mtp_allowed: true,
                                    winning_spec: drafter_spec,
                                });
                            }
                        }
                    }
                }
                return Some(FitLadderResult {
                    params: outcome.params,
                    fitted_layers: fitted_layer_count(outcome.raw_n_gpu_layers),
                    fit_window,
                    experts_in_memory: outcome.experts_in_memory,
                    buft_override_count: outcome.buft_override_count,
                    rung: FitRung::Rung1Ideal,
                    kv_mode: r1_kv_mode,
                    margin_bytes: IDEAL_MARGIN_BYTES,
                    gpu_mtp_allowed: mtp_ok,
                    winning_spec: r1_spec,
                });
            }
            let zero = outcome.raw_n_gpu_layers == 0;
            consider_partial(outcome, r1_kv_mode, IDEAL_MARGIN_BYTES, r1_spec);
            zero
        }
        Err(FitProbeError::HardError) => return None,
        // A "no" to the quick question says nothing about how much fits.
        Err(FitProbeError::NoFit) => !quick,
    };

    // ── Rung 2 (quantize KV): Q8_0 KV + FA ON + 1536 MiB margin ──
    // Skipped if Rung 1 already probed Q8_0 (iGPU / GREENCUBE_KV=q8), or if
    // Rung 1 could not fit even a single layer at 1536 MiB margin (0 layers or
    // NoFit means VRAM < 1536 MiB headroom; jump straight to Rung 3's 768 MiB).
    if policy.allow_q8_kv && r1_probe_kv != FitProbeKv::Q8_0 && !r1_fitted_nothing {
        let r2_spec = FitAttemptSpec {
            kv: FitProbeKv::Q8_0,
            margin_bytes: IDEAL_MARGIN_BYTES,
            window: FitWindow::Roomy,
            yes_or_no: quick,
        };
        match probe(r2_spec) {
            Ok(outcome) => {
                if outcome.every_layer_on_card {
                    let fit_window = normalize_fit_window(outcome.n_ctx);
                    let mtp_ok = gpu_mtp_fits_headroom(
                        fit_window,
                        outcome.experts_in_memory,
                        policy.mtp_companion_bytes,
                    );
                    return Some(FitLadderResult {
                        params: outcome.params,
                        fitted_layers: fitted_layer_count(outcome.raw_n_gpu_layers),
                        fit_window,
                        experts_in_memory: outcome.experts_in_memory,
                        buft_override_count: outcome.buft_override_count,
                        rung: FitRung::Rung2QuantizedKv,
                        kv_mode: FitKvMode::Q8_0,
                        margin_bytes: IDEAL_MARGIN_BYTES,
                        gpu_mtp_allowed: mtp_ok,
                        winning_spec: r2_spec,
                    });
                }
                consider_partial(outcome, FitKvMode::Q8_0, IDEAL_MARGIN_BYTES, r2_spec);
            }
            Err(FitProbeError::HardError) => return None,
            Err(FitProbeError::NoFit) => {}
        }
    }

    // ── Rung 3 (tighter 768 MiB margin, GPU MTP forced OFF) ──
    let (r3_probe_kv, r3_kv_mode) = if policy.allow_q8_kv {
        (FitProbeKv::Q8_0, FitKvMode::Q8_0)
    } else {
        (FitProbeKv::Preferred, pref_kv)
    };
    let rung3 = |outcome: FitAttemptOutcome<P>, spec: FitAttemptSpec| FitLadderResult {
        params: outcome.params,
        fitted_layers: fitted_layer_count(outcome.raw_n_gpu_layers),
        fit_window: normalize_fit_window(outcome.n_ctx),
        experts_in_memory: outcome.experts_in_memory,
        buft_override_count: outcome.buft_override_count,
        rung: FitRung::Rung3TightMargin,
        kv_mode: r3_kv_mode,
        margin_bytes: TIGHT_MARGIN_BYTES,
        gpu_mtp_allowed: false,
        winning_spec: spec,
    };
    for window in [FitWindow::JustEnough, FitWindow::LastResort] {
        let r3_spec = FitAttemptSpec {
            kv: r3_probe_kv,
            margin_bytes: TIGHT_MARGIN_BYTES,
            window,
            yes_or_no: quick || window == FitWindow::LastResort,
        };
        match probe(r3_spec) {
            Ok(outcome) if outcome.every_layer_on_card => return Some(rung3(outcome, r3_spec)),
            Ok(outcome) => {
                let nothing_fits = outcome.raw_n_gpu_layers == 0;
                consider_partial(outcome, r3_kv_mode, TIGHT_MARGIN_BYTES, r3_spec);
                if nothing_fits {
                    break;
                }
            }
            Err(FitProbeError::HardError) => return None,
            // Counted, this means not one layer at this margin, and a shorter
            // window will not bring all of them. Asked quickly, only "not all".
            Err(FitProbeError::NoFit) => {
                if !quick {
                    break;
                }
            }
        }
    }

    // ── Rung 4 (honest partial offload): max GPU layers, MTP off GPU ──
    // Asked quickly, nothing was counted yet: count once, at Rung 3's settings.
    if quick {
        let r4_spec = FitAttemptSpec {
            kv: r3_probe_kv,
            margin_bytes: TIGHT_MARGIN_BYTES,
            window: FitWindow::JustEnough,
            yes_or_no: false,
        };
        match probe(r4_spec) {
            // Memory freed up since the quick answer.
            Ok(outcome) if outcome.every_layer_on_card => return Some(rung3(outcome, r4_spec)),
            Ok(outcome) => consider_partial(outcome, r3_kv_mode, TIGHT_MARGIN_BYTES, r4_spec),
            Err(FitProbeError::HardError) => return None,
            Err(FitProbeError::NoFit) => {}
        }
    }
    best_partial
}

/// Fast-path wrapper around `run_fit_ladder`: when a cached winning rung from a
/// previous launch exists for the same (model, version, hardware, free-RAM
/// bucket), verify that exact winning spec in 1 probe first. On miss (e.g. VRAM
/// tightened because another app opened), transparently run the full 4-rung ladder.
fn run_fit_ladder_with_hint<P, F>(
    policy: FitLadderPolicy,
    cached_hint: Option<CachedFitHint>,
    mut probe: F,
) -> Option<FitLadderResult<P>>
where
    F: FnMut(FitAttemptSpec) -> std::result::Result<FitAttemptOutcome<P>, FitProbeError>,
{
    if let Some(hint) = cached_hint {
        // Only fast-path when skipping failed earlier rungs (Rung 2, 3, or 4);
        // Rung 1 is already probed first with zero extra calls.
        if hint.rung != FitRung::Rung1Ideal && hint.rung != FitRung::None {
            match probe(hint.spec) {
                Ok(outcome) => {
                    let full_fit = outcome.every_layer_on_card;
                    let layers = fitted_layer_count(outcome.raw_n_gpu_layers);
                    let fit_window = normalize_fit_window(outcome.n_ctx);
                    if matches!(hint.rung, FitRung::Rung2QuantizedKv | FitRung::Rung3TightMargin)
                        && full_fit
                    {
                        let mtp_ok = hint.rung == FitRung::Rung2QuantizedKv
                            && gpu_mtp_fits_headroom(
                                fit_window,
                                outcome.experts_in_memory,
                                policy.mtp_companion_bytes,
                            );
                        log::info!(
                            "Auto-Fit cache hit: verified {} in 1 probe (skipped earlier rungs)",
                            hint.rung.label()
                        );
                        return Some(FitLadderResult {
                            params: outcome.params,
                            fitted_layers: layers,
                            fit_window,
                            experts_in_memory: outcome.experts_in_memory,
                            buft_override_count: outcome.buft_override_count,
                            rung: hint.rung,
                            kv_mode: hint.kv_mode,
                            margin_bytes: hint.spec.margin_bytes,
                            gpu_mtp_allowed: mtp_ok,
                            winning_spec: hint.spec,
                        });
                    }
                    if hint.rung == FitRung::Rung4PartialOffload && !full_fit && layers >= 2 {
                        log::info!(
                            "Auto-Fit cache hit: verified Rung 4 partial offload ({layers} layers) in 1 probe"
                        );
                        return Some(FitLadderResult {
                            params: outcome.params,
                            fitted_layers: layers,
                            fit_window,
                            experts_in_memory: outcome.experts_in_memory,
                            buft_override_count: outcome.buft_override_count,
                            rung: FitRung::Rung4PartialOffload,
                            kv_mode: hint.kv_mode,
                            margin_bytes: hint.spec.margin_bytes,
                            gpu_mtp_allowed: false,
                            winning_spec: hint.spec,
                        });
                    }
                }
                Err(FitProbeError::HardError) => return None,
                Err(FitProbeError::NoFit) => {
                    log::info!("Auto-Fit cache hint missed (VRAM tighter); re-probing full ladder");
                }
            }
        }
    }
    run_fit_ladder(policy, probe)
}

/// Ask llama.cpp how much of this model this machine's card can actually hold,
/// using the 4-rung Auto-Fit Ladder so 6-8 GB cards keep every layer on GPU
/// whenever possible instead of spilling 1-4 layers to CPU and collapsing speed.
///
/// Returns the params to load with, and `(n_gpu_layers, 0)`: `layers_on_card`
/// turns it into layers once the model is open and its total is known. `None` means nothing fits, or
/// the file could not be read.
///
/// Deliberately NOT behind the vulkan/metal feature gate: fitting comes from
/// llama.cpp's `common`, which every build has, and a machine without a Vulkan
/// SDK cannot compile that feature — so gating this would mean it was never
/// type-checked on the machine it is written on.
#[allow(dead_code)]
fn fitted_gpu_params(path: &str) -> Option<(std::pin::Pin<Box<LlamaModelParams>>, (u32, u32))> {
    use llama_cpp_2::context::params::{KvCacheType, LlamaContextParams};
    use llama_cpp_2::model::params::FitError;
    use std::ffi::CString;

    let _queued = FIT_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    // ggml_log_level is a C enum; 3 is WARN, so fitting chatter goes to the
    // debug log and only real problems surface. Its Rust type differs by
    // compiler (i32 with MSVC, u32 on Linux), hence the cast where it is used.
    const LOG_LEVEL_WARN: i32 = 3;

    let c_path = CString::new(path).ok()?;
    let n_devices = llama_cpp_2::max_devices().max(1);
    let header = gguf_header(path);
    let block_count = header.as_ref().and_then(|h| h.block_count);
    let allow_q8_kv = header_supports_quantized_kv(header.as_ref());
    let policy = FitLadderPolicy {
        prefer_f16_amd_vulkan: is_discrete_amd_vulkan(),
        allow_q8_kv,
        prefer_q8_kv: prefers_quantized_kv_for_path(allow_q8_kv),
        mtp_companion_bytes: mtp_companion_size_bytes(path),
        one_card: graphics_devices_in_use(&llama_cpp_2::list_llama_ggml_backend_devices()) == 1,
    };

    let build_cparams = |kv: FitProbeKv| -> LlamaContextParams {
        // The window left open (0): llama.cpp keeps every layer it can and
        // shrinks the window down to the minimum it is given before spilling any.
        // Match inference's compact SWA policy so the ladder sees the real
        // sliding-window KV footprint on SWA models.
        let base = LlamaContextParams::default()
            .with_n_ctx(None)
            .with_swa_full(!crate::inference::use_compact_swa());
        match kv {
            FitProbeKv::Preferred => {
                if policy.prefer_f16_amd_vulkan {
                    base.with_type_k(KvCacheType::F16)
                        .with_type_v(KvCacheType::F16)
                        .with_flash_attention_policy(0)
                } else {
                    base
                }
            }
            FitProbeKv::Q8_0 => {
                let (type_k, type_v) = match std::env::var("GREENCUBE_KV").as_deref().map(str::trim)
                {
                    Ok("q4") => (KvCacheType::Q4_0, KvCacheType::Q4_0),
                    Ok("q8_q4") => (KvCacheType::Q8_0, KvCacheType::Q4_0),
                    _ => (KvCacheType::Q8_0, KvCacheType::Q8_0),
                };
                base.with_type_k(type_k)
                    .with_type_v(type_v)
                    .with_flash_attention_policy(1)
            }
        }
    };

    let cache_key = build_fit_cache_key(path, policy.one_card);
    let cached_hint = cache_key.as_ref().and_then(load_cached_fit_hint);
    let winner = run_fit_ladder_with_hint(policy, cached_hint, |spec| {
        // Asked for every layer up front, the fitter only answers yes (it fits,
        // perhaps with a shorter window) or no, and skips counting layers.
        let mut params = Box::pin(if spec.yes_or_no {
            LlamaModelParams::default().with_n_gpu_layers(999)
        } else {
            LlamaModelParams::default()
        });
        let mut cparams = build_cparams(spec.kv);
        let min_context = match spec.window {
            FitWindow::Roomy => GOOD_FIT_CONTEXT,
            FitWindow::JustEnough => {
                cparams = cparams.with_n_ctx(std::num::NonZeroU32::new(GOOD_FIT_CONTEXT));
                GOOD_FIT_CONTEXT
            }
            FitWindow::LastResort => MIN_FIT_CONTEXT,
        };
        let mut margins = vec![spec.margin_bytes; n_devices];
        let kv_label = match spec.kv {
            FitProbeKv::Preferred if policy.prefer_f16_amd_vulkan => "F16 (FA off)",
            FitProbeKv::Preferred => "default",
            FitProbeKv::Q8_0 => "Q8_0 (FA on)",
        };
        let margin_mib = spec.margin_bytes / (1024 * 1024);
        let check = if spec.yes_or_no { "yes/no" } else { "count" };

        match params
            .as_mut()
            .fit_params(&c_path, &mut cparams, &mut margins, min_context, LOG_LEVEL_WARN as _)
        {
            Ok(fit) => {
                let raw_ngl = params.n_gpu_layers();
                let moved_to_memory = params.tensor_buft_override_patterns();
                let experts_in_memory = moved_to_memory.iter().any(|p| p.contains("exps"));
                let buft_override_count = moved_to_memory.len();
                let every_layer_on_card = spec.yes_or_no
                    || every_layer_on_card(raw_ngl, buft_override_count, block_count);
                if !every_layer_on_card {
                    log::info!(
                        "Auto-Fit probe ({kv_label}, {margin_mib} MiB margin, {check}): partial fit (n_gpu_layers={raw_ngl}, ctx={}, experts_in_ram={experts_in_memory}) — trying next rung",
                        fit.n_ctx
                    );
                }
                Ok(FitAttemptOutcome {
                    params,
                    every_layer_on_card,
                    raw_n_gpu_layers: raw_ngl,
                    n_ctx: fit.n_ctx,
                    experts_in_memory,
                    buft_override_count,
                })
            }
            Err(FitError::Failure) => {
                log::info!(
                    "Auto-Fit probe ({kv_label}, {margin_mib} MiB margin, {check}): could not fit — trying next rung"
                );
                Err(FitProbeError::NoFit)
            }
            Err(FitError::Error) => {
                log::info!("Could not fit any layers onto the graphics card: hard fit error");
                Err(FitProbeError::HardError)
            }
        }
    });

    match winner {
        Some(mut win) => {
            if win.experts_in_memory
                && !crate::inference::graphics_is_integrated()
                && moe_cache_fit_enabled()
                && win.params.as_mut().set_cpu_moe_experts()
            {
                win.params.as_mut().set_n_gpu_layers(999);
                win.fitted_layers = 999;
                AUTO_MOE_CACHE_FIT_ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
                log::info!(
                    "Auto-Fit MoE Cache Fit active: routed experts pinned to host RAM (-cmoe), attention layers on GPU"
                );
            }
            if let Some(key) = cache_key {
                save_cached_fit_hint(
                    key,
                    CachedFitHint {
                        rung: win.rung,
                        kv_mode: win.kv_mode,
                        spec: win.winning_spec,
                    },
                );
            }
            store_fit_decision(
                win.rung,
                win.kv_mode,
                win.margin_bytes,
                win.gpu_mtp_allowed,
                win.fit_window,
                win.experts_in_memory,
            );
            let moved_to_memory = win.params.tensor_buft_override_patterns();
            let margin_mib = win.margin_bytes / (1024 * 1024);
            let ctx_label = if win.fit_window == u32::MAX {
                "full trained window".to_string()
            } else {
                format!("{} tokens", win.fit_window)
            };
            log::info!(
                "Auto-Fit Ladder won: {} | kv={}, margin={} MiB, gpu_mtp={}, context={}{}",
                win.rung.label(),
                win.kv_mode.label(),
                margin_mib,
                win.gpu_mtp_allowed,
                ctx_label,
                if win.experts_in_memory { ", experts_in_memory=true" } else { "" }
            );
            if !moved_to_memory.is_empty() {
                log::debug!("Kept in system memory: {}", moved_to_memory.join(", "));
            }
            Some((win.params, (win.fitted_layers, 0)))
        }
        None => {
            log::info!("Auto-Fit Ladder: no layers fit this card on any rung");
            None
        }
    }
}

/// Whether an engine would leave built-in graphics no room under the most it
/// may take from system memory. Mellum 2 (8.1 GB file) sat at 9059 MiB of the
/// 9058 allowed on an Intel Core Ultra 5 125U, and the whole computer froze in
/// it twice with no error from Windows (2026-10-30, 10-31). The engines that
/// stayed under 5 GB there never froze it. Same margin as `fitted_gpu_params`.
fn fills_shared_graphics(file_bytes: u64, shared_bytes: u64) -> bool {
    const MARGIN_BYTES: u64 = 1_536 * 1024 * 1024;
    shared_bytes > 0 && file_bytes + MARGIN_BYTES >= shared_bytes
}

pub fn load_model(path: &str) -> Result<LoadedLlama> {
    let loaded = load_model_inner(path, true)?;
    TRAINED_WINDOW.store(loaded.model.n_ctx_train(), std::sync::atomic::Ordering::Relaxed);
    Ok(loaded)
}

/// The window the engine in use was trained for, from its own file (0 before any load).
static TRAINED_WINDOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The trained window of the engine last loaded, read from its file: the true limit of
/// any engine, catalogued or brought by the person. None before a load.
pub fn trained_window() -> Option<u32> {
    let w = TRAINED_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    (w > 0).then_some(w)
}

/// The same load with the graphics card deliberately left out.
///
/// Used by the startup measurement to time both ways round on the machine in
/// front of us. Specs cannot answer whether offloading helps: on a laptop's
/// low-power integrated chip it measurably HURT generation (an Intel Core Ultra
/// 5 125U, 2026-09-20: Phi-4 Mini wrote at 13.8 tokens/sec on the processor and
/// 9.8 with the chip helping), while on the same machine the larger engine
/// gained. A desktop APU is a different animal again.
///
/// It is a copy beside the engine that answers, so it leaves everything the
/// app knows about that engine alone: where its layers are, its window, its
/// read-ahead. It used to reset them all, as any load does, and on a friend's
/// 8 GB card the speed test made the app believe the chat engine was on the
/// processor: a picture then left it on the card and ran out of room at the
/// last step, and the next chat's window shrank from 49,664 to 16,384 tokens
/// (2026-10-09).
pub fn load_model_cpu_only(path: &str) -> Result<LoadedLlama> {
    preflight_memory(path, false)?;
    log::info!("Loading a copy on the processor only, to measure it");
    load_on_cpu(backend()?, path, false, false)
}

fn load_model_inner(path: &str, allow_gpu: bool) -> Result<LoadedLlama> {
    NO_ROOM_ON_CARD.store(false, std::sync::atomic::Ordering::Relaxed);
    // Read on every build: a CPU-only build has no branch that consults it.
    let _ = allow_gpu;
    // Every load decides this again. Left over from a previous engine it would
    // have the app telling someone their experts run from memory (or locking an
    // old KV mode / MTP cap) while running a different engine.
    reset_fit_state(true);
    DEDICATED_CARD.store(crate::hardware::detect().gpu_vram_gb > 0, std::sync::atomic::Ordering::Relaxed);
    preflight_memory(path, true)?;
    // Whatever was remembered belongs to the model being replaced: different
    // weights, differently shaped memory. A new model starts from nothing.
    crate::inference::forget_prefix_cache();
    let backend = backend()?;

    // Metal first on macOS. Same shape as the Vulkan attempt below: offload
    // every layer, and treat a backend or device failure as recoverable — the
    // CPU path at the end of this function stays the universal fallback, so a
    // Mac that cannot take the model still runs, just slower.
    #[cfg(target_os = "macos")]
    if allow_gpu {
        let fitted = fitted_gpu_params(path);
        let (gpu_params, fitted_layers) = match fitted {
            Some((params, layers)) => (params, Some(layers)),
            None => (Box::pin(LlamaModelParams::default().with_n_gpu_layers(999)), None),
        };
        match LlamaModel::load_from_file(&backend, path, &gpu_params) {
            Ok(model) => {
                let total = model.n_layer();
                let on_card = fitted_layers.map_or(total, |(l, _)| layers_on_card(l, total, model.n_layer_nextn()));
                remember_gpu_layers((on_card, total));
                // "All of it" (u32::MAX) becomes the real number, and an engine
                // trained for less than `GOOD_FIT_CONTEXT` keeps its own limit.
                FIT_WINDOW.fetch_min(model.n_ctx_train(), std::sync::atomic::Ordering::Relaxed);
                crate::inference::decide_step_back_room(backend, &model, path);
                log::info!("Loaded model with Metal acceleration ({on_card}/{total} layers)");
                return Ok(LoadedLlama {
                    _resident_guard: ResidentDropGuard(model.identity_key()),
                    backend,
                    model,
                    acceleration: AccelerationMode::Metal,
                });
            }
            Err(e) => {
                log::warn!("Metal model load failed ({e}); retrying on CPU");
                reset_fit_state(false);
                remember_gpu_layers((0, 0));
            }
        }
    }

    #[cfg(feature = "vulkan")]
    {
        // Attempt Vulkan on ANY real GPU adapter, integrated included — the
        // old dedicated-VRAM gate kept every laptop iGPU on CPU even though
        // the A/B benchmark showed Vulkan winning batch/prefill work there.
        // A failed Vulkan load falls through to the CPU path below.
        // Don't provoke a failure we can predict. Offloading every layer needs
        // room for the whole model plus its working buffers; a 2 GB card and a
        // 2 GB model cannot end well, and on a customer's laptop it didn't —
        // Vulkan failed, and the failure cost them a startup either way.
        // Roughly 1 GB of headroom over the file size, and otherwise we go
        // straight to the CPU path that was always going to serve them.
        // Room for the WEIGHTS AND what sits beside them. Whole-GB truncation
        // made a 5.7 GB model read as "5", so a 6 GB card looked like it had
        // room and took the lot — leaving nothing for the conversation memory
        // and the working buffers. Every message then died inside the GPU with
        // "Failed to run prefill batch" (a real user's RX 5500 running Qwen3.5
        // 9B, 2026-09-20), while Gemma at 4.2 GB was fine on the same card.
        // What sits beside the weights — the conversation's memory and the
        // working buffers — grows with the model, so a flat allowance is wrong
        // at both ends. Measured against a real machine (an 8 GB Radeon RX
        // 6600, 2026-09-19): Gemma at 4.2 GB ran on it happily for weeks, and
        // Qwen3.5 9B at 5.7 GB fit the card on paper and then failed mid-answer
        // every single time. 45% covers the difference, with a 1.6 GB floor for
        // the small engines.
        // SUPERSEDED 2026-09-21 by fitted_gpu_params below. The rule above was
        // all-or-nothing: either the card could hold the whole model plus 45%,
        // or the card went unused. That threw away every machine in between —
        // a 12 GB card and an 18 GB model meant the card sat idle while the
        // processor did all of it, however much memory the machine had.
        //
        // llama.cpp answers this properly now (`-ngl auto`, its default), and
        // our binding exposes it as fit_params: it reads the model's real layer
        // sizes, measures free device memory, and returns how many layers fit
        // with a margin. What does not fit runs on the processor. The history
        // above is kept because it is why the margin is generous.
        if gpu_offload_disabled() {
            log::info!("Skipping Vulkan: a previous run on this GPU failed mid-answer");
        }
        if !allow_gpu {
            log::info!("Skipping Vulkan: this load was asked for on the processor only");
        }
        // The measurement decides where this engine is quicker on THIS machine,
        // and it is not always the card (benchmark::gpu_is_worth_it).
        let measured_against_gpu = !allow_gpu
            || crate::benchmark::gpu_is_worth_it(path).is_some_and(|worth_it| !worth_it);
        if measured_against_gpu && allow_gpu {
            log::info!("Skipping Vulkan: measured slower than the processor for this engine here");
        }
        if crate::hardware::gpu_adapter_present()
            && !gpu_offload_disabled()
            && !measured_against_gpu
        {
            // Experiments only (the probes' sweep): a fixed number of layers on
            // the card instead of the fitter's answer, to measure what each
            // split is worth on a real machine. The app never sets it.
            let fitted = match forced_gpu_layers() {
                Some(0) => return load_on_cpu(backend, path, true, false),
                Some(layers) => {
                    log::info!("Experiment: {layers} layers forced onto the graphics card");
                    Some((Box::pin(LlamaModelParams::default().with_n_gpu_layers(layers)), (layers, 0)))
                }
                None if crate::inference::graphics_is_integrated()
                    && fills_shared_graphics(std::fs::metadata(path).map_or(0, |m| m.len()), crate::hardware::shared_graphics_bytes()) =>
                {
                    log::info!("Skipping Vulkan: this engine would fill all the memory built-in graphics can take");
                    return load_on_cpu(backend, path, true, true);
                }
                None => fitted_gpu_params(path),
            };
            let (gpu_params, fitted_layers) = match fitted {
                Some((params, (on_card, _))) => (params, on_card),
                // Nothing fits — not even one layer, or the fitter could not
                // read the file. The processor path below is the right answer.
                None => {
                    log::info!("Skipping Vulkan: no layers fit this card with a safe margin");
                    NO_ROOM_ON_CARD.store(true, std::sync::atomic::Ordering::Relaxed);
                    // load_on_cpu records the split itself, once the model is
                    // open and its real layer count is known.
                    return load_on_cpu(backend, path, true, false);
                }
            };
            let private_before_load = process_private_bytes();
            crate::cuda_check::engine_going_on_card();
            match LlamaModel::load_from_file(&backend, path, &gpu_params) {
                Ok(model) => {
                    // Record the real layer split and resolved FIT_WINDOW BEFORE
                    // probing with `new_side_context(1_024)` so `window_on_card()`
                    // and `is_partial_gpu_offload()` are accurate during the probe.
                    let total = model.n_layer();
                    let on_card = layers_on_card(fitted_layers, total, model.n_layer_nextn());
                    remember_gpu_layers((on_card, total));
                    // "All of it" (u32::MAX) becomes the real number, and an engine
                    // trained for less than `GOOD_FIT_CONTEXT` keeps its own limit.
                    FIT_WINDOW.fetch_min(model.n_ctx_train(), std::sync::atomic::Ordering::Relaxed);
                    crate::inference::decide_step_back_room(backend, &model, path);
                    size_auto_moe_cache_after_load(path);
                    // Loaded, and no room left beside it for even the smallest
                    // conversation: every answer would come back empty. LFM2.5
                    // 24B (14.5 GB) filled a laptop's built-in graphics this way
                    // and gave five empty answers, where the processor answered
                    // all five (2026-10-14). Any engine too big for the card goes
                    // to the processor instead.
                    let mut side_ok = crate::inference::new_side_context(backend, &model, 1_024).is_ok();
                    if !side_ok && auto_moe_cache_mib() > 0 {
                        log::warn!("Auto MoE expert cache did not fit beside the context; disabling MoE cache and retrying");
                        AUTO_MOE_CACHE_MIB.store(0, std::sync::atomic::Ordering::Relaxed);
                        side_ok = crate::inference::new_side_context(backend, &model, 1_024).is_ok();
                    }
                    if !side_ok {
                        log::warn!("No room on the graphics card for a conversation beside this engine; loading it on the processor");
                        NO_ROOM_ON_CARD.store(true, std::sync::atomic::Ordering::Relaxed);
                        drop(model);
                        reset_fit_state(false);
                        remember_gpu_layers((0, 0));
                        return load_on_cpu(backend, path, true, false);
                    }
                    // Built-in graphics keep the conversation in the PC's own memory, so its
                    // cost is measured as on the processor, within what the chip's share allows.
                    // The table of memory bands gave Cube 4B 4,096 tokens on a 16 GB laptop's Intel
                    // chip, too few for a coding agent's first request (17 Dec).
                    if crate::inference::graphics_is_integrated() && on_card >= total {
                        let fitted = FIT_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
                        let cap = if fitted > 0 { fitted } else { u32::MAX };
                        measure_ram_cost(backend, &model, path, private_before_load, cap);
                    }
                    let decision = fit_decision();
                    match window_on_card() {
                        Some(window) if is_partial_gpu_offload() => {
                            log::info!("Conversation window capped on the card (partial offload): {window} tokens");
                        }
                        Some(window) => log::info!("Conversation window from the card: {window} tokens"),
                        None => log::info!("Conversation window from system memory (integrated graphics or processor)"),
                    }
                    if on_card >= total {
                        log::info!(
                            "Loaded model with {} acceleration (all {total} layers; {}, kv={}, gpu_mtp={})",
                            AccelerationMode::Vulkan.label(),
                            decision.rung.label(),
                            decision.kv_mode.label(),
                            decision.gpu_mtp_allowed
                        );
                    } else {
                        log::info!(
                            "Loaded model with {} acceleration ({on_card} of {total} layers on the card, the rest on the processor; {}, kv={}, gpu_mtp={})",
                            AccelerationMode::Vulkan.label(),
                            decision.rung.label(),
                            decision.kv_mode.label(),
                            decision.gpu_mtp_allowed
                        );
                    }
                    return Ok(LoadedLlama {
                        _resident_guard: ResidentDropGuard(model.identity_key()),
                        backend,
                        model,
                        acceleration: AccelerationMode::Vulkan,
                    });
                }
                Err(e) => {
                    log::warn!("Vulkan model load failed ({e}); retrying on CPU");
                    reset_fit_state(false);
                    remember_gpu_layers((0, 0));
                    let loaded = load_on_cpu(backend, path, true, false);
                    // Otherwise the file is to blame, not the card.
                    if loaded.is_ok() {
                        crate::cuda_check::engine_failed();
                    }
                    return loaded;
                }
            }
        } else if !crate::hardware::gpu_adapter_present() {
            // Only when it is the reason. This used to print whenever Vulkan was
            // skipped, so a log said "no GPU adapter" on machines whose card had
            // been switched off after a failure or measured slower — the real
            // reasons, already logged just above.
            log::info!("Skipping Vulkan load attempt because no GPU adapter was detected");
        }
    }

    load_on_cpu(backend, path, true, false)
}

/// fit_params is documented as not thread safe: it mutates llama.cpp's global
/// logger state. Loads can come from the startup preload, the daily measurement
/// and a model switch at once, so every fit queues here.
static FIT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What a window costs beside an engine on the processor, measured once the engine
/// is in (`measure_ram_cost`). The window itself is worked out from it each time a
/// conversation opens, against the memory free at that moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RamCost {
    path: String,
    /// Work buffers that do not grow with the window.
    fixed: u64,
    /// The cache, per token of window.
    per_token: u64,
    /// Measured for an 8-bit cache (true) or a 16-bit one.
    q8: bool,
    /// Engine weights read from the file as they are used, not yet in memory when measured.
    mapped: u64,
    /// The window decided when the engine came in, against the memory free then.
    window: u32,
    /// The most the device allows beside the engine: on built-in graphics, what llama.cpp
    /// fitted into the chip's share of memory. `u32::MAX` on the processor.
    cap: u32,
    /// Kept free for the engine's own saved states (`snapshot_room`); zero for an engine
    /// that can rewind.
    snapshots: u64,
}

/// An engine that cannot rewind (a hybrid such as Qwen3.5) picks a conversation up only
/// from a saved state, and one is kept only while all saved states stay under a quarter
/// of the free memory (`inference::remember_checkpoint`). With its window sized to every
/// byte free, Qwen3.5 4B left 500-800 MB, turned down every state, and a coding agent's
/// turns read the whole ~10,700-token prompt again, ~160 s each (night of 17 Dec). Room
/// for four states of an agent-sized prompt (16,384 tokens) keeps one.
const SNAPSHOT_ROOM_TOKENS: u64 = 4 * 16_384;

fn snapshot_room(can_rewind: bool, per_token: u64) -> u64 {
    if can_rewind {
        0
    } else {
        SNAPSHOT_ROOM_TOKENS * per_token
    }
}

static RAM_COST: std::sync::Mutex<Option<RamCost>> = std::sync::Mutex::new(None);

/// What stays free for the person's other apps: a tenth of the PC's memory, at least 1.5 GB.
fn ram_margin(total: u64) -> u64 {
    (total / 10).max(3 << 29)
}

/// Practical context-window ceiling for RAM-backed (CPU / shared-RAM iGPU) loads so
/// compact KV caches (`swa_full=false`) keep generous long-chat & PDF memory (32K on 8 GB,
/// 64K on 16 GB, 128K on 24+ GB) without greedily claiming every remaining gigabyte of
/// system RAM or triggering Windows Memory Compression. Dedicated-VRAM cards use
/// `window_on_card()` and are unaffected. Set `GREENCUBE_RAM_WINDOW_CAP=0` to disable or
/// a token count to override.
fn ram_window_ceiling(total: u64) -> u32 {
    if let Ok(raw) = std::env::var("GREENCUBE_RAM_WINDOW_CAP") {
        if let Ok(v) = raw.trim().parse::<u32>() {
            return if v == 0 { u32::MAX } else { v.max(MIN_FIT_CONTEXT) };
        }
    }
    const GB: u64 = 1 << 30;
    if total <= 10 * GB {
        32_768
    } else if total <= 20 * GB {
        65_536
    } else {
        131_072
    }
}

/// The window that fits now: free memory, less the margin and what the engine still needs,
/// over the measured cost per token, bounded by `ram_window_ceiling(total)` and `cost.cap`.
/// Never under `MIN_FIT_CONTEXT`: below it the context's own step-down decides, as before.
fn window_from_cost(cost: &RamCost, available: u64, total: u64) -> u32 {
    let budget = available.saturating_sub(ram_margin(total) + cost.fixed + cost.mapped + cost.snapshots);
    let window = budget / cost.per_token.max(1);
    let ceiling = cost.cap.min(ram_window_ceiling(total));
    let window = u32::try_from(window).unwrap_or(u32::MAX).min(ceiling) / 256 * 256;
    window.max(MIN_FIT_CONTEXT)
}

fn ram_cost() -> Option<RamCost> {
    RAM_COST.lock().ok().and_then(|slot| slot.clone())
}

/// The window the engine answering on the processor has, if its cost was measured.
/// Like `window_on_card` for an engine on a card.
pub fn window_in_ram() -> Option<u32> {
    let cost = ram_cost()?;
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    Some(steady_window_in_ram(&cost, crate::hardware::available_memory_bytes(&sys), sys.total_memory()))
}

/// Whether a second window of `window` tokens fits in the memory free now, with the
/// margin left free. The read-ahead opens one beside the conversation kept loaded between
/// messages; with that window sized to fill free memory less the margin, the second one
/// took the margin and more: a 120,832-token Cube 2B window put the app 2.8 GB higher at
/// each read-ahead and left 0.4 GB free (18 Dec). Not measured for this engine (one on a
/// card): it fits, as before.
pub fn second_window_fits(path: &str, window: u32) -> bool {
    let Some(cost) = ram_cost().filter(|cost| cost.path == path) else { return true };
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    second_window_fits_in(&cost, window, crate::hardware::available_memory_bytes(&sys), sys.total_memory())
}

fn second_window_fits_in(cost: &RamCost, window: u32, available: u64, total: u64) -> bool {
    available >= cost.fixed + cost.per_token * u64::from(window) + ram_margin(total)
}

/// The window decided at load, while the PC keeps at least half its margin free. The
/// engine's own conversation fills memory as it reads, and counting that against it
/// shrank Cube 4B's window on every request (35,328, 34,048, 31,232 tokens, 17 Dec)
/// below what a coding agent had been told at setup. Only other apps squeezing the
/// margin bring it down.
fn steady_window_in_ram(cost: &RamCost, available: u64, total: u64) -> u32 {
    if available >= ram_margin(total) / 2 {
        cost.window
    } else {
        cost.window.min(window_from_cost(cost, available, total))
    }
}

/// Whether that cost was measured for an 8-bit cache (true) or a 16-bit one.
pub fn window_in_ram_kv() -> Option<bool> {
    ram_cost().map(|cost| cost.q8)
}

/// The same window, only when it was measured for this engine file.
pub fn window_in_ram_for(path: &str) -> Option<u32> {
    ram_cost().filter(|cost| cost.path == path)?;
    window_in_ram()
}

/// This process's memory: (in memory now, committed). On Windows the second is its
/// private bytes, so the difference is file pages it has read in, such as weights.
fn process_memory() -> Option<(u64, u64)> {
    let pid = sysinfo::get_current_pid().ok()?;
    let mut sys = sysinfo::System::new();
    sys.refresh_process_specifics(pid, sysinfo::ProcessRefreshKind::new().with_memory());
    sys.process(pid).map(|process| (process.memory(), process.virtual_memory()))
}

/// Let Windows have back the pages of the engine's file that loading went through. They
/// stay cached and return when read, but until then they no longer count as memory in use
/// (2.5 GB for Gemma E4B on the processor, 23 Dec). Other systems count them right already.
fn give_back_file_pages() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Memory::{VirtualQuery, VirtualUnlock, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_MAPPED};
        /// Smaller mappings are not engines.
        const ENGINE_SIZED: usize = 16 << 20;
        let mut at = 0usize;
        let mut region = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: walks this process's own address space. Unlocking pages that were never
        // locked only takes them out of the working set; it always "fails" with that note.
        unsafe {
            while VirtualQuery(Some(at as *const _), &mut region, std::mem::size_of_val(&region)) != 0 {
                if region.Type == MEM_MAPPED && region.State == MEM_COMMIT && region.RegionSize >= ENGINE_SIZED {
                    let _ = VirtualUnlock(region.BaseAddress, region.RegionSize);
                }
                let next = region.BaseAddress as usize + region.RegionSize;
                if next <= at {
                    break;
                }
                at = next;
            }
        }
    }
}

fn process_private_bytes() -> Option<u64> {
    process_memory().map(|(_, private)| private)
}

/// How much memory a window costs beside this engine, measured with the answers' own
/// settings (`inference::context_params_at`): two short-lived conversations, 4,096
/// and 16,384 tokens, and what llama.cpp says it allocated for each. It counts
/// whatever this engine really needs (sliding-window layers, layers that share a cache,
/// work buffers, the cache type), so it holds for any engine a person brings.
///
/// The cost per token used to come from how much this process grew. That is not steady:
/// memory freed a moment earlier is used again without growing, and Granite 4 1B came out
/// at 16 KB a token for a real 28 (23 Dec). The growth still counts for the fixed part
/// when it is larger: the graphics driver and llama.cpp's bookkeeping take 50 to 300 MB
/// that no buffer shows.
///
/// llama.cpp's own fitter could not be used for this on the processor: it weighs
/// against the PC's total memory as if nothing else ran, and it leaves out the
/// processor copy of the weights it repacks for speed (2.5 GB for Cube 4B). It gave
/// Cube 4B its whole 131,072 tokens on a 16 GB laptop and left 0.5 GB free; a table
/// of memory bands had given the same engine 4,096 (17 Dec).
fn measure_ram_cost(backend: &LlamaBackend, model: &LlamaModel, path: &str, private_before_load: Option<u64>, cap: u32) {
    const SMALL: u32 = 4_096;
    const LARGE: u32 = 16_384;
    const MB: u64 = 1 << 20;
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let available = crate::hardware::available_memory_bytes(&sys);
    // The cache the answers will use, decided the same way they decide it.
    let q8 = crate::inference::should_use_quantized_kv(model);
    // (what llama.cpp says it allocated, how much this process grew)
    let probe = |window: u32| -> Option<(u64, u64)> {
        let before = process_private_bytes()?;
        let context = model.new_context(backend, crate::inference::context_params_at(window, q8)).ok()?;
        let after = process_private_bytes()?;
        Some((context.context_bytes() as u64, after.saturating_sub(before)))
    };
    let (Some((small, small_grew)), Some((large, _))) = (probe(SMALL), probe(LARGE)) else {
        log::info!("Window cost in memory not measured; memory bands decide the window");
        return;
    };
    if large <= small {
        log::info!("Window cost in memory not measured ({small} then {large} bytes); memory bands decide the window");
        return;
    }
    let per_token = (large - small) / u64::from(LARGE - SMALL);
    let fixed = small.max(small_grew).saturating_sub(per_token * u64::from(SMALL));
    // Weights the engine reads from its file as it answers: the file, less what loading
    // copied into this process (the processor's repacked weights and the rest), less the
    // file pages already read in (free memory has those out already; on Cube 4B all were).
    let file = std::fs::metadata(path).map_or(0, |m| m.len());
    let (read_in, copied) = match (private_before_load, process_memory()) {
        (Some(before), Some((resident, private))) => (resident.saturating_sub(private), private.saturating_sub(before)),
        _ => (0, 0),
    };
    let mapped = file.saturating_sub(copied).saturating_sub(read_in);
    let snapshots = snapshot_room(crate::inference::can_rewind(model), per_token);
    let mut cost = RamCost { path: path.to_string(), fixed, per_token, q8, mapped, window: 0, cap, snapshots };
    let window = window_from_cost(&cost, available, sys.total_memory());
    cost.window = window;
    log::info!(
        "Window cost in memory: {} KB a token with a {} cache, {} MB fixed, {} MB of the engine still to read in, {} MB kept for saved states; {} tokens fit now ({} MB free)",
        per_token / 1024,
        if q8 { "Q8_0" } else { "16-bit" },
        fixed / MB,
        cost.mapped / MB,
        snapshots / MB,
        window,
        available / MB
    );
    *RAM_COST.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(cost);
}

/// Whether CPU-only mode allows llama.cpp to offload large prompt batches onto
/// an integrated/discrete GPU via the Vulkan host buffer (`op_offload = true`).
/// Off by default (Gemma 4 previously emitted `<pad>` under Intel iGPU op
/// offload on 10 Dec); set `GREENCUBE_CPU_OP_OFFLOAD=1` for A/B tests.
pub(crate) fn cpu_op_offload_enabled() -> bool {
    std::env::var("GREENCUBE_CPU_OP_OFFLOAD")
        .is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
}

/// Whether a CPU-only load should keep weights in plain system RAM (`no_host = true`)
/// so llama.cpp activates `CPU_REPACK` (8x8 AVX2/AVX-VNNI SIMD repacking).
///
/// Previously `load_on_cpu` passed `with_no_host(false)` (placing weights in
/// `Vulkan_Host`, which skips `CPU_REPACK`) while `inference::on_processor_only`
/// set `with_op_offload(false)` (preventing Vulkan from helping with prompt
/// batches). Keep `plain_memory = true` whenever op-offload is disabled or the
/// model would fill shared graphics memory.
fn cpu_plain_memory(op_offload_enabled: bool, fills_shared: bool) -> bool {
    fills_shared || !op_offload_enabled
}

/// Every layer on the processor, and say so out loud. `resident`: this is the
/// engine that will answer, so the split is recorded; a measurement copy
/// records nothing.
fn load_on_cpu(backend: &'static LlamaBackend, path: &str, resident: bool, fills_shared: bool) -> Result<LoadedLlama> {
    let private_before_load = if resident { process_private_bytes() } else { None };
    // Explicit n_gpu_layers(0) ensures Vulkan/Metal defaults never hijack a CPU load;
    // with_no_host(true) skips Vulkan host buffers (CPU_REPACK stays active; historical
    // E4B 88 vs 17 tok/s shared-memory case only applied before op-offload turned off 10 Dec).
    let plain_memory = cpu_plain_memory(cpu_op_offload_enabled(), fills_shared);
    // Map the file instead of copying it: beside a built-in graphics chip llama.cpp's automatic
    // choice is a full copy, for the chip's sake, even with every layer on the processor. The
    // tables that are not repacked (1.9 GB of Gemma E4B) then stay in memory for nothing.
    let cpu_params = LlamaModelParams::default()
        .with_n_gpu_layers(0)
        .with_no_host(plain_memory)
        .with_use_mmap(true);
    match LlamaModel::load_from_file(&backend, path, &cpu_params) {
        Ok(model) => {
            log::info!("Loaded model on CPU (no_host={plain_memory})");
            if resident {
                reset_fit_state(false);
                remember_gpu_layers((0, model.n_layer()));
                crate::inference::decide_step_back_room(backend, &model, path);
                give_back_file_pages();
                measure_ram_cost(backend, &model, path, private_before_load, u32::MAX);
            }
            Ok(LoadedLlama {
                _resident_guard: ResidentDropGuard(model.identity_key()),
                backend,
                model,
                acceleration: AccelerationMode::Cpu,
            })
        }
        Err(cpu_error) => {
            log::warn!(
                "Default CPU model load failed ({}); retrying without memory mapping",
                cpu_error
            );
            let cpu_error_text = cpu_error.to_string();
            let model = match LlamaModel::load_from_file(
                &backend,
                path,
                &LlamaModelParams::default()
                    .with_n_gpu_layers(0)
                    .with_no_host(plain_memory)
                    .with_use_mmap(false),
            ) {
                Ok(m) => m,
                Err(no_mmap_error) => {
                    if resident {
                        reset_fit_state(false);
                        remember_gpu_layers((0, 0));
                    }
                    return Err(anyhow::Error::new(no_mmap_error)).with_context(|| {
                        format!(
                            "Failed to load model from {} (default CPU load failed: {}; no-mmap retry also failed)",
                            path, cpu_error_text
                        )
                    });
                }
            };

            log::info!("Loaded model on CPU without memory mapping");
            if resident {
                reset_fit_state(false);
                remember_gpu_layers((0, model.n_layer()));
                crate::inference::decide_step_back_room(backend, &model, path);
                measure_ram_cost(backend, &model, path, private_before_load, u32::MAX);
            }
            Ok(LoadedLlama {
                _resident_guard: ResidentDropGuard(model.identity_key()),
                backend,
                model,
                acceleration: AccelerationMode::Cpu,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests below share what the app knows about the engine.
    static ENGINE_STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// What the "what your computer can do" screen reads. Nothing loaded means
    /// nothing to claim — never "0 layers", which would read as a failure.
    #[test]
    fn layer_split_is_only_reported_once_something_has_loaded() {
        let _state = ENGINE_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        remember_gpu_layers((0, 0));
        assert_eq!(gpu_layers_in_use(), None, "nothing loaded yet");

        remember_gpu_layers((28, 34));
        assert_eq!(gpu_layers_in_use(), Some((28, 34)));

        // Everything on the processor is a real answer, not an absent one.
        remember_gpu_layers((0, 34));
        assert_eq!(gpu_layers_in_use(), Some((0, 34)));
    }

    /// The speed test's processor copy is not the engine that answers: what
    /// the app knows about that engine stays as it was (a friend's 8 GB card,
    /// 2026-10-09).
    #[test]
    fn a_measurement_copy_leaves_the_answering_engine_alone() {
        use std::sync::atomic::Ordering::Relaxed;
        let _state = ENGINE_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // E4B whole on a card of its own, as loaded at startup.
        remember_gpu_layers((42, 42));
        store_fit_decision(FitRung::Rung1Ideal, FitKvMode::F16, IDEAL_MARGIN_BYTES, true, 49_664, false);
        DEDICATED_CARD.store(true, Relaxed);

        // A file that is not an engine: the load fails, and must fail without
        // having touched anything.
        let not_an_engine = std::env::temp_dir().join(format!("greencube-not-an-engine-{}.gguf", std::process::id()));
        std::fs::write(&not_an_engine, b"not an engine").unwrap();
        assert!(load_model_cpu_only(&not_an_engine.to_string_lossy()).is_err());
        let _ = std::fs::remove_file(&not_an_engine);

        assert_eq!(gpu_layers_in_use(), Some((42, 42)), "still on the card");
        assert_eq!(window_on_card(), Some(49_664), "the window stays the card's");
        assert_eq!(fit_rung(), FitRung::Rung1Ideal);
        assert_eq!(fit_kv_mode(), FitKvMode::F16);
        assert_eq!(fit_margin_mib(), 1_536);
        assert!(gpu_mtp_allowed());
    }

    /// llama.cpp's "-1" means the whole engine fits — the best case, which
    /// 0.1.41 read as "nothing fits" and sent to the processor.
    #[test]
    fn a_whole_engine_that_fits_goes_on_the_graphics_card() {
        assert_eq!(fitted_layer_count(-1), u32::MAX);
        assert_eq!(fitted_layer_count(0), 0);
        assert_eq!(fitted_layer_count(20), 20);
        // The loader turns "all" into the engine's real layer count.
        assert_eq!(layers_on_card(fitted_layer_count(-1), 35, 0), 35);
    }

    fn outcome(raw_n_gpu_layers: i32, n_ctx: u32) -> FitAttemptOutcome<&'static str> {
        FitAttemptOutcome {
            params: "ok",
            every_layer_on_card: every_layer_on_card(raw_n_gpu_layers, 0, Some(48)),
            raw_n_gpu_layers,
            n_ctx,
            experts_in_memory: false,
            buft_override_count: 0,
        }
    }

    /// Rung 1 (ideal) stops immediately on the very first probe when all layers
    /// fit with 1536 MiB margin, allowing GPU MTP only when context + drafter
    /// size leave comfortable headroom, and locking F16 on AMD Vulkan (or Auto
    /// on other discrete GPUs).
    #[test]
    fn auto_fit_ladder_rung1_stops_immediately_when_all_layers_fit() {
        let amd_policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: true,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 350 * 1024 * 1024,
            one_card: false,
        };
        let mut attempts = Vec::new();
        let win = run_fit_ladder(amd_policy, |spec| {
            attempts.push(spec);
            Ok(outcome(-1, 32_768))
        })
        .expect("Rung 1 should win");

        assert_eq!(attempts.len(), 1, "must stop after Rung 1 without extra fit_params calls");
        assert_eq!(
            attempts[0],
            FitAttemptSpec {
                kv: FitProbeKv::Preferred,
                margin_bytes: IDEAL_MARGIN_BYTES,
                window: FitWindow::Roomy,
                yes_or_no: false,
            }
        );
        assert_eq!(win.rung, FitRung::Rung1Ideal);
        assert_eq!(win.kv_mode, FitKvMode::F16);
        assert_eq!(win.margin_bytes, IDEAL_MARGIN_BYTES);
        assert_eq!(win.fitted_layers, u32::MAX);
        assert_eq!(win.fit_window, 32_768);
        assert!(win.gpu_mtp_allowed);

        // Tight Rung 1 fit (ctx shrunk to 4096) or bulky MTP (> 512 MiB so +256 MiB
        // runtime overhead > 768 MiB) must disable GPU MTP even on Rung 1.
        let win_tight_r1 = run_fit_ladder(amd_policy, |_| Ok(outcome(-1, 4_096))).expect("Rung 1 win");
        assert_eq!(win_tight_r1.rung, FitRung::Rung1Ideal);
        assert!(!win_tight_r1.gpu_mtp_allowed, "tight 4k Rung 1 must not let GPU MTP erode margin");

        // A >512 MiB drafter (e.g. DFlash Q8_0 at 654 MiB) stays OFF on Rung 1 when
        // VRAM cannot absorb the wider drafter margin, and turns ON when the wider
        // margin probe proves `drafter + 256 MiB overhead + 768 MiB OS headroom` fits.
        let bulky_r1_policy = FitLadderPolicy {
            mtp_companion_bytes: 600 * 1024 * 1024, // 600 + 256 MiB overhead = 856 MiB > 768 MiB
            ..amd_policy
        };
        let win_bulky_r1_tight = run_fit_ladder(bulky_r1_policy, |spec| {
            if spec.margin_bytes == IDEAL_MARGIN_BYTES {
                Ok(outcome(-1, 32_768))
            } else {
                Err(FitProbeError::NoFit)
            }
        })
        .expect("Rung 1 win");
        assert!(
            !win_bulky_r1_tight.gpu_mtp_allowed,
            "bulky drafter must stay off GPU on Rung 1 when wider margin probe does not fit"
        );
        let win_bulky_r1_roomy = run_fit_ladder(bulky_r1_policy, |_| Ok(outcome(-1, 32_768)))
            .expect("Rung 1 roomy win");
        assert!(
            win_bulky_r1_roomy.gpu_mtp_allowed,
            "bulky drafter is allowed on Rung 1 once wider margin probe proves VRAM headroom"
        );

        // Non-AMD-Vulkan discrete GPU (e.g. CUDA) leaves KV mode as Auto on Rung 1.
        let other_policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: false,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 0,
            one_card: false,
        };
        let win_other = run_fit_ladder(other_policy, |_| Ok(outcome(-1, 0))).expect("Rung 1 win");
        assert_eq!(win_other.rung, FitRung::Rung1Ideal);
        assert_eq!(win_other.kv_mode, FitKvMode::Auto);
        assert_eq!(win_other.fit_window, u32::MAX, "0 means full trained window");
        assert!(win_other.gpu_mtp_allowed);

        // Integrated GPU (or explicit GREENCUBE_KV=q8) probes Q8_0 directly on Rung 1
        // without wasting an F16 probe first.
        let igpu_policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: false,
            allow_q8_kv: true,
            prefer_q8_kv: true,
            mtp_companion_bytes: 444 * 1024 * 1024, // real Q8_0 12B MTP (444 + 256 = 700 <= 768 MiB)
            one_card: false,
        };
        let mut igpu_attempts = Vec::new();
        let win_igpu = run_fit_ladder(igpu_policy, |spec| {
            igpu_attempts.push(spec);
            Ok(outcome(-1, 16_384))
        })
        .expect("iGPU Rung 1 win");
        assert_eq!(
            igpu_attempts,
            vec![FitAttemptSpec {
                kv: FitProbeKv::Q8_0,
                margin_bytes: IDEAL_MARGIN_BYTES,
                window: FitWindow::Roomy,
                yes_or_no: false,
            }]
        );
        assert_eq!(win_igpu.rung, FitRung::Rung1Ideal);
        assert_eq!(win_igpu.kv_mode, FitKvMode::Q8_0);
        assert!(win_igpu.gpu_mtp_allowed);
    }

    /// Rung 2 (quantize KV) rescues a card that spilled 4/48 layers on Rung 1
    /// (the RX 5700 XT + Cube 12B Compact scenario): locks Q8_0 KV at 1536 MiB
    /// margin, stops before Rung 3, and gates GPU MTP on context >= 8192 plus
    /// comfortable VRAM headroom (including runtime compute overhead).
    #[test]
    fn auto_fit_ladder_rung2_locks_q8_kv_and_gates_gpu_mtp_on_headroom() {
        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: true,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 444 * 1024 * 1024, // 444 + 256 = 700 MiB <= 768 MiB
            one_card: false,
        };
        let mut attempts = Vec::new();
        let win = run_fit_ladder(policy, |spec| {
            attempts.push(spec);
            match spec {
                FitAttemptSpec {
                    kv: FitProbeKv::Preferred,
                    margin_bytes: IDEAL_MARGIN_BYTES,
                    ..
                } => Ok(outcome(44, 8_192)), // spilled 4/48 layers!
                FitAttemptSpec {
                    kv: FitProbeKv::Q8_0,
                    margin_bytes: IDEAL_MARGIN_BYTES,
                    ..
                } => Ok(outcome(-1, 16_384)), // all 48/48 layers fit with Q8_0 KV!
                other => panic!("should not escalate past Rung 2: {other:?}"),
            }
        })
        .expect("Rung 2 should win");

        assert_eq!(attempts.len(), 2);
        assert_eq!(win.rung, FitRung::Rung2QuantizedKv);
        assert_eq!(win.kv_mode, FitKvMode::Q8_0);
        assert_eq!(win.margin_bytes, IDEAL_MARGIN_BYTES);
        assert_eq!(win.fitted_layers, u32::MAX);
        assert_eq!(win.fit_window, 16_384);
        assert!(win.gpu_mtp_allowed, "ctx 16384 >= 8192 and 444 MiB MTP leaves comfortable headroom");

        // Tight fitted context (< 8192) on Rung 2 keeps MTP off GPU.
        let win_tight_ctx = run_fit_ladder(policy, |spec| match spec.kv {
            FitProbeKv::Preferred => Ok(outcome(44, 4_096)),
            FitProbeKv::Q8_0 => Ok(outcome(-1, 6_144)),
        })
        .expect("Rung 2 win");
        assert_eq!(win_tight_ctx.rung, FitRung::Rung2QuantizedKv);
        assert_eq!(win_tight_ctx.kv_mode, FitKvMode::Q8_0);
        assert!(!win_tight_ctx.gpu_mtp_allowed, "ctx < 8192 must keep MTP off GPU");

        // Oversized MTP drafter (> 512 MiB so +256 MiB runtime overhead > 768 MiB)
        // on Rung 2 keeps MTP off GPU even with large ctx.
        let bulky_mtp_policy = FitLadderPolicy {
            mtp_companion_bytes: 600 * 1024 * 1024,
            ..policy
        };
        let win_bulky = run_fit_ladder(bulky_mtp_policy, |spec| match spec.kv {
            FitProbeKv::Preferred => Ok(outcome(44, 4_096)),
            FitProbeKv::Q8_0 => Ok(outcome(-1, 16_384)),
        })
        .expect("Rung 2 win");
        assert!(!win_bulky.gpu_mtp_allowed, "bulky MTP + runtime overhead eroding 1536 MiB margin must stay off GPU");
    }

    /// Rung 3 uses Q8_0 directly at 768 MiB for Q8-safe architectures (avoiding
    /// Windows WDDM VRAM eviction measured with F16 @ 768 MiB) and always forces
    /// GPU MTP off.
    #[test]
    fn auto_fit_ladder_rung3_uses_q8_at_tight_margin_with_mtp_off() {
        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: true,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 200 * 1024 * 1024,
            one_card: false,
        };

        let mut attempts = Vec::new();
        let win = run_fit_ladder(policy, |spec| {
            attempts.push(spec);
            match spec {
                FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, .. } => Ok(outcome(40, 8_192)),
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: IDEAL_MARGIN_BYTES, .. } => Ok(outcome(44, 8_192)),
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, .. } => Ok(outcome(-1, 8_192)),
                other => panic!("unexpected probe on Q8-safe Rung 3: {other:?}"),
            }
        })
        .expect("Rung 3 Q8_0 should win");
        assert_eq!(
            attempts,
            vec![
                FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, window: FitWindow::Roomy, yes_or_no: false },
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: IDEAL_MARGIN_BYTES, window: FitWindow::Roomy, yes_or_no: false },
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, window: FitWindow::JustEnough, yes_or_no: false },
            ]
        );
        assert_eq!(win.rung, FitRung::Rung3TightMargin);
        assert_eq!(win.kv_mode, FitKvMode::Q8_0);
        assert_eq!(win.margin_bytes, TIGHT_MARGIN_BYTES);
        assert_eq!(win.fit_window, GOOD_FIT_CONTEXT);
        assert!(!win.gpu_mtp_allowed, "Rung 3 must ALWAYS force MTP off GPU");

        // When Rung 1 already used Q8_0 (iGPU / GREENCUBE_KV=q8), Rung 2 is skipped
        // cleanly and Rung 3 jumps directly to Q8_0 @ 768 MiB.
        let igpu_policy = FitLadderPolicy {
            prefer_q8_kv: true,
            ..policy
        };
        let mut igpu_attempts = Vec::new();
        let win_igpu = run_fit_ladder(igpu_policy, |spec| {
            igpu_attempts.push(spec);
            match spec.margin_bytes {
                IDEAL_MARGIN_BYTES => Ok(outcome(44, 4_096)),
                TIGHT_MARGIN_BYTES => Ok(outcome(-1, 8_192)),
                _ => unreachable!(),
            }
        })
        .expect("iGPU Rung 3 win");
        assert_eq!(
            igpu_attempts,
            vec![
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: IDEAL_MARGIN_BYTES, window: FitWindow::Roomy, yes_or_no: false },
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, window: FitWindow::JustEnough, yes_or_no: false },
            ]
        );
        assert_eq!(win_igpu.rung, FitRung::Rung3TightMargin);
        assert!(!win_igpu.gpu_mtp_allowed);
    }

    /// Architectures outside the Q8_0 allowlist (e.g. phi3) skip Q8_0 rungs
    /// completely and still get rescued by Rung 3 with Preferred (F16) @ 768 MiB.
    #[test]
    fn auto_fit_ladder_skips_q8_rungs_when_model_does_not_support_quantized_kv() {
        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: true,
            allow_q8_kv: false,
            prefer_q8_kv: false,
            mtp_companion_bytes: 0,
            one_card: false,
        };
        let mut attempts = Vec::new();
        let win = run_fit_ladder(policy, |spec| {
            attempts.push(spec);
            match spec.margin_bytes {
                IDEAL_MARGIN_BYTES => Ok(outcome(38, 8_192)),
                TIGHT_MARGIN_BYTES => Ok(outcome(-1, 8_192)),
                _ => unreachable!(),
            }
        })
        .expect("Rung 3 should still rescue non-Q8 models");

        assert_eq!(
            attempts,
            vec![
                FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, window: FitWindow::Roomy, yes_or_no: false },
                FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: TIGHT_MARGIN_BYTES, window: FitWindow::JustEnough, yes_or_no: false },
            ]
        );
        assert_eq!(win.rung, FitRung::Rung3TightMargin);
        assert_eq!(win.kv_mode, FitKvMode::F16);
        assert!(!win.gpu_mtp_allowed);
    }

    /// Rung 4 (honest partial offload) keeps the max GPU layer count (and fewest
    /// spilled MoE expert overrides) across all attempted rungs, preserves that
    /// winner's KV mode, forces MTP off GPU, and skips redundant Rung 2 probes
    /// when Rung 1 returned 0 layers or `NoFit`.
    #[test]
    fn auto_fit_ladder_rung4_picks_max_gpu_layers_and_disables_gpu_mtp() {
        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: true,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 200 * 1024 * 1024,
            one_card: false,
        };
        let win = run_fit_ladder(policy, |spec| match spec {
            FitAttemptSpec { window: FitWindow::LastResort, .. } => Err(FitProbeError::NoFit),
            FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, .. } => Ok(outcome(30, 8_192)),
            FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: IDEAL_MARGIN_BYTES, .. } => Ok(outcome(35, 8_192)),
            FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, .. } => Ok(outcome(42, 8_192)),
            other => panic!("unexpected probe: {other:?}"),
        })
        .expect("Rung 4 should pick the best partial offload");

        assert_eq!(win.rung, FitRung::Rung4PartialOffload);
        assert_eq!(win.fitted_layers, 42);
        assert_eq!(win.fit_window, GOOD_FIT_CONTEXT, "a split engine keeps a usable conversation");
        assert_eq!(win.kv_mode, FitKvMode::Q8_0);
        assert_eq!(win.margin_bytes, TIGHT_MARGIN_BYTES);
        assert!(!win.gpu_mtp_allowed);

        // Tie on layer count: prefer the wider 1536 MiB safety margin over 768 MiB.
        let win_tie = run_fit_ladder(policy, |spec| match spec {
            FitAttemptSpec { window: FitWindow::LastResort, .. } => Err(FitProbeError::NoFit),
            FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, .. } => Ok(outcome(36, 8_192)),
            FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: IDEAL_MARGIN_BYTES, .. } => Ok(outcome(40, 8_192)),
            FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, .. } => Ok(outcome(40, 8_192)),
            other => panic!("unexpected probe: {other:?}"),
        })
        .expect("Rung 4 tie-break");
        assert_eq!(win_tie.fitted_layers, 40);
        assert_eq!(win_tie.margin_bytes, IDEAL_MARGIN_BYTES, "wider safety margin wins layer ties");
        assert_eq!(win_tie.kv_mode, FitKvMode::Q8_0);
        assert!(!win_tie.gpu_mtp_allowed);

        // MoE models: every layer is on the card (a count of 48 + the output one), with
        // some experts in system memory. That is not a whole engine on the card.
        // Rung 4 must prefer FEWER spilled expert overrides (more experts on GPU) ahead of margin.
        let win_moe = run_fit_ladder(policy, |spec| {
            let overrides = match spec {
                FitAttemptSpec { window: FitWindow::LastResort, .. } => return Err(FitProbeError::NoFit),
                FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, .. } => 30,
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: IDEAL_MARGIN_BYTES, .. } => 26,
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, .. } => 18,
                other => panic!("unexpected probe: {other:?}"),
            };
            Ok(FitAttemptOutcome {
                params: "moe",
                every_layer_on_card: every_layer_on_card(49, overrides, Some(48)),
                raw_n_gpu_layers: 49,
                n_ctx: 8_192,
                experts_in_memory: true,
                buft_override_count: overrides,
            })
        })
        .expect("Rung 4 MoE win");
        assert_eq!(win_moe.rung, FitRung::Rung4PartialOffload);
        assert_eq!(win_moe.buft_override_count, 18, "must keep more MoE experts on GPU");
        assert_eq!(win_moe.margin_bytes, TIGHT_MARGIN_BYTES);
        assert!(!win_moe.gpu_mtp_allowed);

        // Hard error on attempt 1 aborts immediately (no wasted retries on bad files).
        let mut hard_attempts = 0usize;
        let none = run_fit_ladder::<(), _>(policy, |_| {
            hard_attempts += 1;
            Err(FitProbeError::HardError)
        });
        assert!(none.is_none());
        assert_eq!(hard_attempts, 1);

        // Zero layers on Rung 1 skips redundant Rung 2 at 1536 MiB and jumps to Rung 3.
        let mut zero_attempts = Vec::new();
        let none_zero = run_fit_ladder(policy, |spec| {
            zero_attempts.push(spec);
            Ok(outcome(0, 4_096))
        });
        assert!(none_zero.is_none());
        assert_eq!(
            zero_attempts,
            vec![
                FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, window: FitWindow::Roomy, yes_or_no: false },
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, window: FitWindow::JustEnough, yes_or_no: false },
            ]
        );

        // Err(NoFit) on Rung 1 (< 1536 MiB free VRAM) also skips redundant Rung 2.
        let mut nofit_attempts = Vec::new();
        let win_nofit = run_fit_ladder(policy, |spec| {
            nofit_attempts.push(spec);
            match spec.window {
                FitWindow::JustEnough => Ok(outcome(24, 8_192)),
                FitWindow::Roomy | FitWindow::LastResort => Err(FitProbeError::NoFit),
            }
        })
        .expect("Rung 3/4 should still rescue after Rung 1 NoFit");
        assert_eq!(
            nofit_attempts,
            vec![
                FitAttemptSpec { kv: FitProbeKv::Preferred, margin_bytes: IDEAL_MARGIN_BYTES, window: FitWindow::Roomy, yes_or_no: false },
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, window: FitWindow::JustEnough, yes_or_no: false },
                FitAttemptSpec { kv: FitProbeKv::Q8_0, margin_bytes: TIGHT_MARGIN_BYTES, window: FitWindow::LastResort, yes_or_no: true },
            ]
        );
        assert_eq!(win_nofit.fitted_layers, 24);
    }

    /// A short window is only worth it when it saves the last layer. Cube 12B
    /// Compact on an 8 GB card fitted whole with 4,864 tokens at Rung 2 and
    /// stopped there, though a little more of the card bought 8,192.
    #[test]
    fn auto_fit_ladder_takes_a_short_window_only_to_keep_every_layer() {
        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: true,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 444 * 1024 * 1024,
            one_card: false,
        };
        let mut attempts = Vec::new();
        let short = run_fit_ladder(policy, |spec| {
            attempts.push(spec.window);
            match spec.window {
                FitWindow::Roomy | FitWindow::JustEnough => Ok(outcome(47, 8_192)),
                FitWindow::LastResort => Ok(outcome(-1, 5_376)),
            }
        })
        .expect("every layer fits with a shorter window");
        assert_eq!(
            attempts,
            vec![FitWindow::Roomy, FitWindow::Roomy, FitWindow::JustEnough, FitWindow::LastResort]
        );
        assert_eq!(short.rung, FitRung::Rung3TightMargin);
        assert_eq!(short.fit_window, 5_376);
        assert_eq!(short.fitted_layers, u32::MAX);
        assert!(!short.gpu_mtp_allowed);
    }

    /// Two cards that hold the whole engine between them are a full fit. Asked
    /// for "every layer", `fit_params` answers 36 for Cube 2B's 35 layers plus
    /// the output one; read as a split, it cost two more rungs and the drafter.
    #[test]
    fn two_cards_holding_every_layer_are_a_full_fit() {
        assert!(every_layer_on_card(-1, 0, None), "one card, nothing changed");
        assert!(every_layer_on_card(36, 0, Some(35)), "two cards, all shared out");
        assert!(!every_layer_on_card(35, 0, Some(35)), "one layer is on the processor");
        assert!(!every_layer_on_card(36, 4, Some(35)), "experts in system memory");
        assert!(!every_layer_on_card(36, 0, None), "unknown total: do not guess");

        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: false,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 94 * 1024 * 1024,
            one_card: false,
        };
        let mut attempts = 0;
        let win = run_fit_ladder(policy, |_| {
            attempts += 1;
            Ok(outcome(49, 65_280))
        })
        .expect("both cards together hold it");
        assert_eq!(attempts, 1);
        assert_eq!(win.rung, FitRung::Rung1Ideal);
        assert_eq!(win.fit_window, 65_280);
        assert!(win.gpu_mtp_allowed);
    }

    /// One card: each rung only asks whether every layer fits, and the layers
    /// are counted once, when none does. Counting is most of a load on a tight
    /// card: 7-10 s of pretend loads for Cube 2B on an Intel laptop, against
    /// 2-3 s for a yes or no.
    #[test]
    fn one_card_asks_yes_or_no_and_counts_layers_once() {
        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: true,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 444 * 1024 * 1024,
            one_card: true,
        };
        let ask = |kv, margin_bytes, window, yes_or_no| FitAttemptSpec { kv, margin_bytes, window, yes_or_no };
        let quick_rungs = vec![
            ask(FitProbeKv::Preferred, IDEAL_MARGIN_BYTES, FitWindow::Roomy, true),
            ask(FitProbeKv::Q8_0, IDEAL_MARGIN_BYTES, FitWindow::Roomy, true),
            ask(FitProbeKv::Q8_0, TIGHT_MARGIN_BYTES, FitWindow::JustEnough, true),
            ask(FitProbeKv::Q8_0, TIGHT_MARGIN_BYTES, FitWindow::LastResort, true),
        ];
        // A "yes" is every layer, with the window the fitter settled on.
        let yes = |n_ctx: u32| -> std::result::Result<FitAttemptOutcome<&'static str>, FitProbeError> {
            Ok(FitAttemptOutcome {
                params: "ok",
                every_layer_on_card: true,
                raw_n_gpu_layers: 999,
                n_ctx,
                experts_in_memory: false,
                buft_override_count: 0,
            })
        };

        let roomy = run_fit_ladder(policy, |_| yes(0)).expect("a roomy card");
        assert_eq!(roomy.rung, FitRung::Rung1Ideal);
        assert!(roomy.gpu_mtp_allowed);

        // Every layer fits once the margin is tight: three quick answers.
        let mut attempts = Vec::new();
        let tight = run_fit_ladder(policy, |spec| {
            attempts.push(spec);
            match spec.margin_bytes {
                IDEAL_MARGIN_BYTES => Err(FitProbeError::NoFit),
                _ => yes(GOOD_FIT_CONTEXT),
            }
        })
        .expect("every layer fits at the tight margin");
        assert_eq!(attempts, quick_rungs[..3].to_vec());
        assert_eq!(tight.rung, FitRung::Rung3TightMargin);
        assert_eq!(tight.fit_window, GOOD_FIT_CONTEXT);
        assert_eq!(layers_on_card(tight.fitted_layers, 35, 0), 35);

        // A split engine: four "no"s, then the one count, at Rung 3's settings.
        let mut attempts = Vec::new();
        let split = run_fit_ladder(policy, |spec| {
            attempts.push(spec);
            if spec.yes_or_no {
                Err(FitProbeError::NoFit)
            } else {
                Ok(outcome(30, GOOD_FIT_CONTEXT))
            }
        })
        .expect("most layers fit");
        let mut expected = quick_rungs.clone();
        expected.push(ask(FitProbeKv::Q8_0, TIGHT_MARGIN_BYTES, FitWindow::JustEnough, false));
        assert_eq!(attempts, expected);
        assert_eq!(split.rung, FitRung::Rung4PartialOffload);
        assert_eq!(split.fitted_layers, 30);
        assert_eq!(split.fit_window, GOOD_FIT_CONTEXT);
        assert!(!split.gpu_mtp_allowed);

        // Too big for the card: the count finds nothing, or the output layer alone.
        for counted in [Err(FitProbeError::NoFit), Ok(0), Ok(1)] {
            let none = run_fit_ladder(policy, |spec| {
                if spec.yes_or_no {
                    return Err(FitProbeError::NoFit);
                }
                counted.map(|layers| outcome(layers, MIN_FIT_CONTEXT))
            });
            assert!(none.is_none(), "{counted:?}");
        }
    }

    fn device(
        backend: &str,
        device_type: llama_cpp_2::LlamaBackendDeviceType,
        id: Option<&str>,
    ) -> llama_cpp_2::LlamaBackendDevice {
        llama_cpp_2::LlamaBackendDevice {
            index: 0,
            name: String::new(),
            description: String::new(),
            backend: backend.to_string(),
            memory_total: 0,
            memory_free: 0,
            device_type,
            device_id: id.map(str::to_string),
        }
    }

    /// The quick yes or no is for one device only, so the devices are counted
    /// the way llama.cpp picks them for a load.
    #[test]
    fn devices_are_counted_the_way_llama_cpp_picks_them() {
        use llama_cpp_2::LlamaBackendDeviceType::{Cpu, Gpu, IntegratedGpu};
        let card = |backend, id| device(backend, Gpu, Some(id));
        let processor = device("CPU", Cpu, None);
        let count = graphics_devices_in_use;

        assert_eq!(count(&[processor.clone()]), 0);
        assert_eq!(count(&[device("Vulkan", IntegratedGpu, None), processor.clone()]), 1);
        assert_eq!(
            count(&[card("CUDA", "0000:01:00.0"), card("Vulkan", "0000:01:00.0"), processor]),
            1,
            "one card that two backends list"
        );
        assert_eq!(count(&[card("Vulkan", "0000:01:00.0"), card("Vulkan", "0000:02:00.0")]), 2);
        assert_eq!(count(&[device("Vulkan", Gpu, None), device("Vulkan", Gpu, None)]), 2, "no ids: two");
        assert_eq!(
            count(&[card("Vulkan", "0000:01:00.0"), device("Vulkan", IntegratedGpu, Some("0000:00:02.0"))]),
            1,
            "a card leaves built-in graphics out"
        );
        assert_eq!(
            count(&[device("Vulkan", IntegratedGpu, None), device("SYCL", IntegratedGpu, None)]),
            1,
            "built-in graphics that two backends list"
        );
        assert_eq!(count(&[device("Vulkan", IntegratedGpu, None), device("Vulkan", IntegratedGpu, None)]), 2);
        assert_eq!(count(&[device("RPC", Gpu, None), card("Vulkan", "0000:01:00.0")]), 2, "a remote one counts");
    }

    /// llama.cpp's count also holds the output layer (and any drafting blocks):
    /// 35 for Cube 2B's 35 layers leaves the first one on the processor. It was
    /// shown as "all 35", and the window was not capped for the split.
    #[test]
    fn the_layer_count_leaves_out_the_output_layer() {
        assert_eq!(layers_on_card(u32::MAX, 35, 0), 35, "all");
        assert_eq!(layers_on_card(36, 35, 0), 35);
        assert_eq!(layers_on_card(35, 35, 0), 34);
        assert_eq!(layers_on_card(999, 35, 0), 35, "asked for every layer");
        assert_eq!(layers_on_card(1, 35, 0), 0, "the output layer alone");
        assert_eq!(layers_on_card(0, 35, 0), 0);
        // One drafting block after 47 main ones: all of them take 49.
        assert_eq!(layers_on_card(49, 47, 1), 47);
        assert_eq!(layers_on_card(45, 47, 1), 43);
    }

    /// Regression test for the RX 5700 XT partial-offload context blow-up:
    /// previously `window_on_card()` returned `None` whenever `on_card < total`,
    /// causing callers to size F16 KV from 48 GB system RAM (32,768 tokens!).
    #[test]
    fn card_window_caps_partial_offload_instead_of_falling_back_to_system_ram() {
        // Full offload on dedicated card keeps the full card window.
        assert_eq!(
            card_window_for(true, 49_664, 42, 42, FitRung::Rung1Ideal),
            Some(49_664)
        );
        // Partial offload (44/48 layers) respects fit_window instead of returning None!
        assert_eq!(
            card_window_for(true, 4_096, 44, 48, FitRung::Rung4PartialOffload),
            Some(4_096)
        );
        // Partial offload never blows past PARTIAL_OFFLOAD_MAX_WINDOW (8192).
        assert_eq!(
            card_window_for(true, 32_768, 44, 48, FitRung::Rung4PartialOffload),
            Some(PARTIAL_OFFLOAD_MAX_WINDOW)
        );
        // Rung 4 with missing fit_window still caps safely at MIN_FIT_CONTEXT (4096).
        assert_eq!(
            card_window_for(true, 0, 44, 48, FitRung::Rung4PartialOffload),
            Some(MIN_FIT_CONTEXT)
        );
        // Integrated GPU, CPU-only, or unloaded still defer to system RAM (None).
        assert_eq!(card_window_for(false, 8_192, 42, 42, FitRung::Rung1Ideal), None);
        assert_eq!(card_window_for(true, 8_192, 0, 48, FitRung::None), None);
        assert_eq!(card_window_for(true, 8_192, 0, 0, FitRung::None), None);
    }

    fn architecture_in(bytes: &[u8]) -> Option<String> {
        gguf_header_from_reader(&mut std::io::Cursor::new(bytes)).map(|h| h.architecture)
    }

    #[test]
    fn gguf_header_reader_finds_the_layer_count_when_the_file_has_one() {
        let without = synthetic_gguf_with_arch("gemma4");
        assert_eq!(
            gguf_header_from_reader(&mut std::io::Cursor::new(&without)),
            Some(GgufHeader { architecture: "gemma4".into(), block_count: None })
        );

        // Same file with one more entry: gemma4.block_count = 35.
        let mut with = without.clone();
        with[16..24].copy_from_slice(&3u64.to_le_bytes());
        let key = b"gemma4.block_count";
        with.extend_from_slice(&(key.len() as u64).to_le_bytes());
        with.extend_from_slice(key);
        with.extend_from_slice(&4u32.to_le_bytes()); // GGUF_TYPE_UINT32
        with.extend_from_slice(&35u32.to_le_bytes());
        assert_eq!(
            gguf_header_from_reader(&mut std::io::Cursor::new(&with)),
            Some(GgufHeader { architecture: "gemma4".into(), block_count: Some(35) })
        );

        // Cut off in the middle of the count: the architecture still stands.
        with.truncate(with.len() - 2);
        assert_eq!(
            gguf_header_from_reader(&mut std::io::Cursor::new(&with)),
            Some(GgufHeader { architecture: "gemma4".into(), block_count: None })
        );
    }

    /// Minimal GGUF v3 header builder for testing `gguf_header_from_reader`.
    fn synthetic_gguf_with_arch(arch: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&3u32.to_le_bytes()); // version 3
        buf.extend_from_slice(&0u64.to_le_bytes()); // tensor_count
        buf.extend_from_slice(&2u64.to_le_bytes()); // kv_count = 2
        // KV #1: dummy u32 entry before general.architecture to verify skipping works
        let k1 = b"general.file_type";
        buf.extend_from_slice(&(k1.len() as u64).to_le_bytes());
        buf.extend_from_slice(k1);
        buf.extend_from_slice(&4u32.to_le_bytes()); // GGUF_TYPE_UINT32
        buf.extend_from_slice(&7u32.to_le_bytes());
        // KV #2: general.architecture = arch
        let k2 = b"general.architecture";
        buf.extend_from_slice(&(k2.len() as u64).to_le_bytes());
        buf.extend_from_slice(k2);
        buf.extend_from_slice(&8u32.to_le_bytes()); // GGUF_TYPE_STRING
        buf.extend_from_slice(&(arch.len() as u64).to_le_bytes());
        buf.extend_from_slice(arch.as_bytes());
        buf
    }

    #[test]
    fn a_measured_window_leaves_the_margin_and_the_engine_room() {
        const GB: u64 = 1 << 30;
        // Cube 4B on a 16 GB laptop (17 Dec): 29 KB a token (8-bit, sliding layers at full size),
        // 640 MB of work buffers, 1.7 GB of weights still to read in.
        let mut cost = RamCost { path: "e4b".into(), fixed: 640 << 20, per_token: 29 * 1024, q8: true, mapped: 1_700 << 20, window: 0, cap: u32::MAX, snapshots: 0 };
        let window = window_from_cost(&cost, 6 * GB, 16 * GB);
        let used = u64::from(window) * cost.per_token + cost.fixed + cost.mapped;
        assert!(6 * GB - used >= ram_margin(16 * GB), "the margin stays free");
        assert!(window >= 32_768 && window < 131_072, "a coding agent's window, not the whole trained one: {window}");
        assert_eq!(window % 256, 0);
        // Little free: the floor, and the context's own step-down takes it from there.
        assert_eq!(window_from_cost(&cost, 3 * GB, 16 * GB), MIN_FIT_CONTEXT);
        // The margin grows with the PC: a tenth of 64 GB.
        assert_eq!(ram_margin(64 * GB), 64 * GB / 10);
        assert_eq!(ram_margin(8 * GB), 3 << 29);
        // Once decided, the engine's own reading does not shrink it; other apps taking the margin do.
        cost.window = window;
        assert_eq!(steady_window_in_ram(&cost, 2 * GB, 16 * GB), window, "its own conversation filling memory");
        assert_eq!(steady_window_in_ram(&cost, GB / 2, 16 * GB), MIN_FIT_CONTEXT, "the PC squeezed");
        // Built-in graphics: never past what the chip's share of memory was fitted for.
        let chip = RamCost { cap: 20_000, ..cost };
        assert_eq!(window_from_cost(&chip, 6 * GB, 16 * GB), 19_968);
    }

    #[test]
    fn a_second_window_needs_its_own_room_and_the_margin() {
        const GB: u64 = 1 << 30;
        const MB: u64 = 1 << 20;
        // Cube 2B on built-in graphics, 16 GB laptop (18 Dec): 18 KB a token, 678 MB fixed.
        let cost = RamCost { path: "e2b".into(), fixed: 678 * MB, per_token: 18 * 1024, q8: true, mapped: 0, window: 0, cap: u32::MAX, snapshots: 0 };
        // Generous ceilings preserve long-chat memory (32K on 8 GB, 64K on 16 GB, 128K on 24+ GB)
        // while preventing 120K-token RAM spikes on 8-16 GB laptops.
        assert_eq!(window_from_cost(&cost, 4_439 * MB, 16 * GB), 65_536);
        assert_eq!(window_from_cost(&cost, 4_439 * MB, 8 * GB), 32_768);
        assert_eq!(ram_window_ceiling(32 * GB), 131_072);
        // When free RAM is tighter (3,200 MB), the window fills available budget up to margin,
        // so a second window beside it would eat into the margin and is refused.
        let tight = window_from_cost(&cost, 3_200 * MB, 16 * GB);
        assert!(second_window_fits_in(&cost, tight, 3_200 * MB, 16 * GB), "alone, the window fits by construction");
        let after_one = 3_200 * MB - cost.fixed - u64::from(tight) * cost.per_token;
        assert!(!second_window_fits_in(&cost, tight, after_one, 16 * GB), "a second one beside it would take the margin");
        assert!(second_window_fits_in(&cost, 65_536, 8 * GB, 16 * GB), "with room for both it still reads ahead");
    }

    #[test]
    fn an_engine_that_cannot_rewind_keeps_room_for_its_saved_states() {
        const GB: u64 = 1 << 30;
        const MB: u64 = 1 << 20;
        assert_eq!(snapshot_room(true, 14 * 1024), 0, "an engine that rewinds needs none");
        // Qwen3.5 4B on built-in graphics, 16 GB laptop (17 Dec): 14 KB a token, 897 MB fixed, 5.68 GB free.
        let per_token = 14 * 1024;
        let hybrid = RamCost {
            path: "qwen".into(), fixed: 897 * MB, per_token, q8: true, mapped: 0, window: 0, cap: u32::MAX,
            snapshots: snapshot_room(false, per_token),
        };
        let available = 5_680 * MB;
        let window = window_from_cost(&hybrid, available, 16 * GB);
        let used = u64::from(window) * per_token + hybrid.fixed;
        // Free after the window: the margin plus the room, so one agent-sized state passes the quarter rule.
        let free_after = available - used;
        assert!(free_after >= ram_margin(16 * GB) + hybrid.snapshots - 256 * per_token);
        assert!(free_after / 4 >= 16_384 * per_token, "a 16,384-token state can be kept: {} MB free", free_after / MB);
        let without = RamCost { snapshots: 0, ..hybrid.clone() };
        // At 5.68 GB free both hit the 64K RAM ceiling cleanly; under tighter RAM (3.6 GB free),
        // snapshot reservation actively trims the window so checkpoints remain affordable.
        assert_eq!(window, 65_536);
        assert!(window_from_cost(&without, 3_600 * MB, 16 * GB) > window_from_cost(&hybrid, 3_600 * MB, 16 * GB));
    }

    #[test]
    fn projector_header_says_whether_it_can_hear() {
        fn kv_bool(out: &mut Vec<u8>, key: &[u8], value: bool) {
            out.extend_from_slice(&(key.len() as u64).to_le_bytes());
            out.extend_from_slice(key);
            out.extend_from_slice(&7u32.to_le_bytes());
            out.push(u8::from(value));
        }
        fn kv_str(out: &mut Vec<u8>, key: &[u8], value: &[u8]) {
            out.extend_from_slice(&(key.len() as u64).to_le_bytes());
            out.extend_from_slice(key);
            out.extend_from_slice(&8u32.to_le_bytes());
            out.extend_from_slice(&(value.len() as u64).to_le_bytes());
            out.extend_from_slice(value);
        }
        let file = |audio: Option<bool>| {
            let mut out = b"GGUF".to_vec();
            out.extend_from_slice(&3u32.to_le_bytes());
            out.extend_from_slice(&0u64.to_le_bytes());
            out.extend_from_slice(&(if audio.is_some() { 3u64 } else { 2 }).to_le_bytes());
            kv_str(&mut out, b"general.architecture", b"clip");
            kv_bool(&mut out, b"clip.has_vision_encoder", true);
            if let Some(a) = audio {
                kv_bool(&mut out, b"clip.has_audio_encoder", a);
            }
            out
        };
        let hears = |bytes: Vec<u8>| projector_hears_from_reader(&mut std::io::Cursor::new(bytes));
        assert_eq!(hears(file(Some(true))), Some(true));
        assert_eq!(hears(file(Some(false))), Some(false));
        assert_eq!(hears(file(None)), Some(false), "a sight-only projector does not hear");
        assert_eq!(hears(b"NOPE".to_vec()), None);
    }

    #[test]
    fn gguf_header_reader_identifies_architecture_and_rejects_non_gguf() {
        let gemma = synthetic_gguf_with_arch("gemma4");
        assert_eq!(architecture_in(&gemma).as_deref(), Some("gemma4"));
        let phi = synthetic_gguf_with_arch("phi3");
        assert_eq!(architecture_in(&phi).as_deref(), Some("phi3"));
        assert_eq!(architecture_in(b"not a gguf file"), None);

        // Large string array (> 65,536 elements, e.g. Gemma 4's 262k vocab) before
        // `general.architecture` must be skipped cleanly instead of bailing out.
        let mut big_vocab = Vec::new();
        big_vocab.extend_from_slice(b"GGUF");
        big_vocab.extend_from_slice(&3u32.to_le_bytes());
        big_vocab.extend_from_slice(&0u64.to_le_bytes());
        big_vocab.extend_from_slice(&2u64.to_le_bytes());
        let tk = b"tokenizer.ggml.tokens";
        big_vocab.extend_from_slice(&(tk.len() as u64).to_le_bytes());
        big_vocab.extend_from_slice(tk);
        big_vocab.extend_from_slice(&9u32.to_le_bytes()); // GGUF_TYPE_ARRAY
        big_vocab.extend_from_slice(&8u32.to_le_bytes()); // elem_type = STRING
        big_vocab.extend_from_slice(&70_000u64.to_le_bytes());
        for _ in 0..70_000 {
            big_vocab.extend_from_slice(&0u64.to_le_bytes());
        }
        let ak = b"general.architecture";
        big_vocab.extend_from_slice(&(ak.len() as u64).to_le_bytes());
        big_vocab.extend_from_slice(ak);
        big_vocab.extend_from_slice(&8u32.to_le_bytes());
        big_vocab.extend_from_slice(&6u64.to_le_bytes());
        big_vocab.extend_from_slice(b"gemma4");
        assert_eq!(architecture_in(&big_vocab).as_deref(), Some("gemma4"));
    }
}

#[cfg(test)]
mod launch_memory_tests {
    use super::{cpu_plain_memory, fills_shared_graphics, too_big_to_load_unasked};
    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn an_engine_that_fills_built_in_graphics_stays_on_the_processor() {
        const SHARED: u64 = 9058 * 1024 * 1024;
        assert!(fills_shared_graphics(8_071_293_600, SHARED));
        assert!(!fills_shared_graphics(5 * GB, SHARED));
        assert!(!fills_shared_graphics(8_071_293_600, 18 * GB));
        assert!(!fills_shared_graphics(8_071_293_600, 0));
    }

    #[test]
    fn cpu_load_enables_cpu_repack_whenever_op_offload_is_off() {
        assert!(cpu_plain_memory(false, false));
        assert!(cpu_plain_memory(false, true));
        assert!(!cpu_plain_memory(true, false));
        assert!(cpu_plain_memory(true, true));
    }

    #[test]
    fn only_an_engine_far_bigger_than_free_memory_waits() {
        assert!(too_big_to_load_unasked(4 * GB, 8 * GB));
        assert!(!too_big_to_load_unasked(7 * GB, 8 * GB));
        assert!(!too_big_to_load_unasked(3 * GB, 3 * GB));
        assert!(!too_big_to_load_unasked(GB, 0));
    }

    #[test]
    fn cached_fit_hint_skips_failed_rungs_and_falls_back_when_vram_drops() {
        use super::{
            run_fit_ladder_with_hint, CachedFitHint, FitAttemptOutcome, FitAttemptSpec,
            FitKvMode, FitLadderPolicy, FitProbeError, FitProbeKv, FitRung, FitWindow,
            IDEAL_MARGIN_BYTES, TIGHT_MARGIN_BYTES,
        };
        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: false,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: 0,
            one_card: true,
        };
        let r3_hint = CachedFitHint {
            rung: FitRung::Rung3TightMargin,
            kv_mode: FitKvMode::Q8_0,
            spec: FitAttemptSpec {
                kv: FitProbeKv::Q8_0,
                margin_bytes: TIGHT_MARGIN_BYTES,
                window: FitWindow::JustEnough,
                yes_or_no: true,
            },
        };

        // 1. Cache hit: verifies Rung 3 in exactly 1 probe (skips Rung 1 & Rung 2).
        let mut probes = 0usize;
        let win = run_fit_ladder_with_hint(policy, Some(r3_hint), |spec| {
            probes += 1;
            if spec.margin_bytes == TIGHT_MARGIN_BYTES && spec.kv == FitProbeKv::Q8_0 {
                Ok(FitAttemptOutcome {
                    params: (),
                    every_layer_on_card: true,
                    raw_n_gpu_layers: -1,
                    n_ctx: 8_192,
                    experts_in_memory: false,
                    buft_override_count: 0,
                })
            } else {
                Err(FitProbeError::NoFit)
            }
        })
        .expect("cached rung 3 should win");
        assert_eq!(probes, 1, "cached rung 3 must take exactly 1 probe");
        assert_eq!(win.rung, FitRung::Rung3TightMargin);

        // 2. VRAM dropped (cached Rung 2 misses): cleanly falls back to full ladder and wins Rung 3.
        let r2_hint = CachedFitHint {
            rung: FitRung::Rung2QuantizedKv,
            kv_mode: FitKvMode::Q8_0,
            spec: FitAttemptSpec {
                kv: FitProbeKv::Q8_0,
                margin_bytes: IDEAL_MARGIN_BYTES,
                window: FitWindow::Roomy,
                yes_or_no: true,
            },
        };
        let mut fallback_probes = 0usize;
        let win2 = run_fit_ladder_with_hint(policy, Some(r2_hint), |spec| {
            fallback_probes += 1;
            if spec.margin_bytes == TIGHT_MARGIN_BYTES && spec.kv == FitProbeKv::Q8_0 {
                Ok(FitAttemptOutcome {
                    params: (),
                    every_layer_on_card: true,
                    raw_n_gpu_layers: -1,
                    n_ctx: 8_192,
                    experts_in_memory: false,
                    buft_override_count: 0,
                })
            } else {
                Err(FitProbeError::NoFit)
            }
        })
        .expect("fallback ladder should recover on Rung 3");
        assert!(fallback_probes > 1, "missed hint must re-probe the full ladder");
        assert_eq!(win2.rung, FitRung::Rung3TightMargin);

        // 3. Cached hints expire after 7 days so temporary low-VRAM launches never stick forever.
        let key = super::FitCacheKey {
            filename: "gemma-4-E4B.gguf".into(),
            file_size_bytes: 4_200_000_000,
            app_version: env!("CARGO_PKG_VERSION").into(),
            gpu_vram_gb: 8,
            free_ram_bucket_gb: 4,
            compact_swa: false,
            kv_env: String::new(),
            one_card: true,
        };
        let now = 2_000_000_000u64;
        let fresh = vec![super::CachedFitEntry {
            key: key.clone(),
            hint: r3_hint,
            saved_at_unix: now - 3 * 86_400,
        }];
        let expired = vec![super::CachedFitEntry {
            key: key.clone(),
            hint: r3_hint,
            saved_at_unix: now - 8 * 86_400,
        }];
        assert_eq!(super::find_fresh_fit_hint(&fresh, &key, now), Some(r3_hint));
        assert_eq!(super::find_fresh_fit_hint(&expired, &key, now), None);
    }

    #[test]
    fn rung1_proves_headroom_for_large_dflash_drafters_and_falls_back_when_tight() {
        use super::{
            FitAttemptOutcome, FitLadderPolicy, FitProbeError, FitRung, IDEAL_MARGIN_BYTES,
            run_fit_ladder,
        };
        let full_outcome = |n_ctx: u32| FitAttemptOutcome {
            params: (),
            every_layer_on_card: true,
            raw_n_gpu_layers: -1,
            n_ctx,
            experts_in_memory: false,
            buft_override_count: 0,
        };

        let dflash_bytes: u64 = 685_133_504; // Qwen 3.5 4B DFlash Q8_0 (~654 MiB)
        let expected_margin = super::roomy_drafter_margin_bytes(dflash_bytes)
            .expect("654 MiB drafter exceeds 512 MiB default Rung 1 slice");
        assert!(expected_margin > IDEAL_MARGIN_BYTES);
        assert_eq!(super::roomy_drafter_margin_bytes(444 * 1024 * 1024), None);

        let policy = FitLadderPolicy {
            prefer_f16_amd_vulkan: false,
            allow_q8_kv: true,
            prefer_q8_kv: false,
            mtp_companion_bytes: dflash_bytes,
            one_card: true,
        };

        // Roomy GPU (e.g. 8-24 GB): follow-up probe at `expected_margin` fits -> GPU DFlash allowed.
        let mut roomy_margins = Vec::new();
        let roomy = run_fit_ladder(policy, |spec| {
            roomy_margins.push(spec.margin_bytes);
            Ok(full_outcome(32_768))
        })
        .expect("roomy Rung 1 win");
        assert_eq!(roomy_margins, vec![IDEAL_MARGIN_BYTES, expected_margin]);
        assert_eq!(roomy.rung, FitRung::Rung1Ideal);
        assert_eq!(roomy.margin_bytes, expected_margin);
        assert!(roomy.gpu_mtp_allowed);

        // Tight GPU: 1536 MiB fits, `expected_margin` does not -> still wins Rung 1 with GPU drafter OFF.
        let tight = run_fit_ladder(policy, |spec| {
            if spec.margin_bytes == IDEAL_MARGIN_BYTES {
                Ok(full_outcome(16_384))
            } else {
                Err(FitProbeError::NoFit)
            }
        })
        .expect("tight Rung 1 fallback");
        assert_eq!(tight.rung, FitRung::Rung1Ideal);
        assert_eq!(tight.margin_bytes, IDEAL_MARGIN_BYTES);
        assert!(!tight.gpu_mtp_allowed);
    }

    #[test]
    fn auto_moe_cache_budget_reserves_headroom_and_clamps_safely() {
        use super::compute_auto_moe_cache_mib;
        // Tight VRAM below reserve + 256 MiB floor disables cache safely.
        assert_eq!(compute_auto_moe_cache_mib(2_048, 2_560), 0);
        assert_eq!(compute_auto_moe_cache_mib(2_815, 2_560), 0);
        // 12 GB card after -cmoe loads ~2.4 GB attention/shared -> ~8.7 GB free -> ~6.1 GB LRFU cache.
        assert_eq!(compute_auto_moe_cache_mib(8_700, 2_560), 6_140);
        // 8 GB card after -cmoe -> ~5.5 GB free -> ~2.9 GB LRFU cache.
        assert_eq!(compute_auto_moe_cache_mib(5_500, 2_560), 2_940);
        // Large card clamps at 12 GiB ceiling.
        assert_eq!(compute_auto_moe_cache_mib(20_000, 2_560), 12_288);
    }
}
