//! Portable AMD HIP (ROCm 7.x / 10.0) engine pack eligibility, Windows DLL
//! isolation order, and crash-counter fallback mirroring `cuda_check.rs`.
//!
//! Why portable DLL isolation matters on Windows:
//! AMD Radeon Adrenalin installs a driver copy of `amdhip64.dll` in `C:\Windows\System32`.
//! Pre-loading our pack's own DLLs in `HIP_WINDOWS_PRELOAD_ORDER` by full path before
//! loading `ggml-hip.dll` ensures Windows binds to our version-matched portable runtime
//! instead of crashing on a mismatched System32 copy.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::engine_backends::{gpu_engine, GpuEngine, HIP_PACK_FOLDER};

/// Consecutive failed HIP starts before transparently falling back to Vulkan.
pub const HIP_GIVE_UP_AFTER: u32 = 2;

/// RDNA 2, RDNA 3, RDNA 3.5 (Ryzen AI / Strix Halo), and RDNA 4 targets compiled
/// into GreenCube's Portable AMD HIP pack.
/// Polaris (`gfx803`, RX 580) and RDNA 1 (`gfx1010`, RX 5700 XT) intentionally stay
/// on Vulkan where they are faster and rock-solid on Windows.
pub const SUPPORTED_HIP_TARGETS: &[&str] = &[
    "gfx1030", // RX 6800 / 6900 / 6950 XT (RDNA 2)
    "gfx1031", // RX 6700 XT (RDNA 2)
    "gfx1032", // RX 6600 / 6600 XT (RDNA 2)
    "gfx1100", // RX 7900 XT / XTX (RDNA 3)
    "gfx1101", // RX 7700 XT / 7800 XT (RDNA 3)
    "gfx1102", // RX 7600 (RDNA 3)
    "gfx1150", // Ryzen AI 300 Strix Point (RDNA 3.5)
    "gfx1151", // Ryzen AI Max Strix Halo (RDNA 3.5)
    "gfx1200", // RDNA 4
    "gfx1201", // RX 9070 / 9070 XT (RDNA 4)
];

/// Exact dependency preload sequence inside `C:\models\engines\rocm-*\` on Windows
/// so `ggml-hip.dll` binds to our portable runtime rather than `System32\amdhip64.dll`.
pub const HIP_WINDOWS_PRELOAD_ORDER: &[&str] = &[
    "amd_comgr.dll",
    "amdhip64.dll",
    "rocblas.dll",
    "hipblas.dll",
    "ggml-hip.dll",
];

/// Whether an AMD GPU target ISA is supported by GreenCube's portable HIP pack.
pub fn target_supported(gfx_arch: &str) -> bool {
    let norm = gfx_arch.trim().to_ascii_lowercase();
    SUPPORTED_HIP_TARGETS.iter().any(|&t| t == norm)
}

/// Whether a Windows DXGI / Linux adapter display name belongs to an allowlisted
/// RDNA 2 / 3 / 3.5 / 4 AMD GPU (explicitly rejecting Polaris RX 4xx/5xx, Vega,
/// and RDNA 1 RX 5300/5500/5600/5700 so they stay rock-solid on Vulkan).
pub fn adapter_name_supported(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() || (!lower.contains("radeon") && !lower.contains("amd") && !lower.contains("gfx")) {
        return false;
    }
    if target_supported(&lower) {
        return true;
    }
    // Explicit legacy exclusions (Polaris, Vega, RDNA 1).
    const BLOCKED: &[&str] = &[
        "rx 460", "rx 470", "rx 480", "rx 550", "rx 560", "rx 570", "rx 580", "rx 590",
        "vega", "rx 5300", "rx 5500", "rx 5600", "rx 5700", "r9 ", "r7 ", "hd ",
    ];
    if BLOCKED.iter().any(|b| lower.contains(b)) {
        return false;
    }
    // Allowlisted RDNA 2 / 3 / 3.5 / 4 consumer, workstation, and APU families.
    const ALLOWED: &[&str] = &[
        "rx 6400", "rx 6500", "rx 6600", "rx 6650", "rx 6700", "rx 6750", "rx 6800", "rx 6900", "rx 6950",
        "rx 7600", "rx 7700", "rx 7800", "rx 7900",
        "rx 9060", "rx 9070",
        "w6600", "w6800", "w7500", "w7600", "w7700", "w7800", "w7900", "r9700",
        "660m", "680m", "740m", "760m", "780m", "880m", "890m", "8050s", "8060s",
    ];
    ALLOWED.iter().any(|a| lower.contains(a))
}

/// Can the AMD HIP pack run on this computer? Checked once before downloading or loading.
pub fn runs_here() -> Result<(), String> {
    static ANSWER: OnceLock<Result<(), String>> = OnceLock::new();
    ANSWER
        .get_or_init(|| {
            if std::env::var("GREENCUBE_HIP")
                .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
            {
                return Err("AMD HIP disabled by GREENCUBE_HIP=0".into());
            }
            let Some(name) = crate::hardware::amd_adapter_name() else {
                return Err("no AMD Radeon adapter detected".into());
            };
            if std::env::var("GREENCUBE_HIP")
                .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
            {
                return Ok(());
            }
            if adapter_name_supported(&name) {
                Ok(())
            } else {
                Err(format!("AMD adapter '{name}' is not on the RDNA 2/3/3.5/4 HIP allowlist"))
            }
        })
        .clone()
}

/// Pre-load portable AMD ROCm/HIP DLLs from `pack_dir` in `HIP_WINDOWS_PRELOAD_ORDER`
/// (excluding `ggml-hip.dll`, which `load_backends_from_path` loads right after) so
/// Windows binds to GreenCube's portable copy instead of `System32\amdhip64.dll`.
#[cfg(windows)]
pub fn preload_windows_hip_dlls(pack_dir: &Path) {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::System::LibraryLoader::{
        LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
    };

    for &dll in HIP_WINDOWS_PRELOAD_ORDER {
        if dll.eq_ignore_ascii_case("ggml-hip.dll") {
            continue;
        }
        let full = pack_dir.join(dll);
        if !full.is_file() {
            continue;
        }
        let wide = HSTRING::from(full.as_os_str());
        // SAFETY: `wide` outlives `LoadLibraryExW`; intentionally leaked for process lifetime
        // because `ggml-hip.dll` depends on these runtime DLLs while loaded.
        match unsafe {
            LoadLibraryExW(
                PCWSTR(wide.as_ptr()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            )
        } {
            Ok(_) => log::debug!("Preloaded portable HIP dependency {}", full.display()),
            Err(e) => log::warn!("Could not preload {}: {e}", full.display()),
        }
    }
}

#[cfg(not(windows))]
pub fn preload_windows_hip_dlls(_pack_dir: &Path) {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HipStart {
    Settled,
    Trying,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HipEvent {
    GoingOnCard,
    Worked,
    Failed,
    AppClosing,
}

impl HipStart {
    /// Identical crash-safe state machine to `cuda_check::Start`.
    pub fn after(self, event: HipEvent, noted: impl Fn() -> u32) -> (Self, Option<u32>) {
        match (self, event) {
            (Self::Settled, HipEvent::GoingOnCard) => (Self::Trying, Some(noted() + 1)),
            (Self::Trying, HipEvent::Failed) => (Self::Failed, None),
            (Self::Trying | Self::Failed, HipEvent::Worked) => (Self::Settled, Some(0)),
            (Self::Trying, HipEvent::AppClosing) => (Self::Settled, Some(noted().saturating_sub(1))),
            (same, _) => (same, None),
        }
    }
}

static START: Mutex<HipStart> = Mutex::new(HipStart::Settled);

fn happened(event: HipEvent) {
    let Ok(mut start) = START.lock() else { return };
    let (next, count) = start.after(event, noted_starts);
    *start = next;
    if let Some(count) = count {
        note_starts(count);
    }
}

fn starts_file() -> Option<PathBuf> {
    Some(
        crate::models::models_dir()
            .join("engines")
            .join(format!("{HIP_PACK_FOLDER}.starts")),
    )
}

/// Parse persisted `<app_version> <count>` crash-counter file; resets on app update.
pub fn parse_failed_starts(noted: &str, app_version: &str) -> u32 {
    let mut parts = noted.split_whitespace();
    if parts.next() != Some(app_version) {
        return 0;
    }
    parts.next().and_then(|c| c.parse().ok()).unwrap_or(0)
}

fn noted_starts() -> u32 {
    starts_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map_or(0, |noted| parse_failed_starts(&noted, env!("CARGO_PKG_VERSION")))
}

fn note_starts(count: u32) {
    let Some(file) = starts_file() else { return };
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let noted = if count == 0 {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        std::fs::write(&file, format!("{} {count}", env!("CARGO_PKG_VERSION")))
    };
    if let Err(e) = noted {
        log::warn!("Could not note the AMD HIP start in {}: {e}", file.display());
    }
}

/// Wrap HIP backend library loading so an immediate crash counts toward the fallback threshold.
pub fn while_loading<T>(load: impl FnOnce() -> T) -> T {
    let failed_before = noted_starts();
    note_starts(failed_before + 1);
    let loaded = load();
    note_starts(failed_before);
    loaded
}

/// Whether HIP should be skipped in favor of Vulkan based on crash history.
pub fn keeps_failing(failed_starts: u32) -> bool {
    failed_starts >= HIP_GIVE_UP_AFTER
}

/// Live persisted crash check used by `engine_backends.rs`.
pub fn pack_keeps_failing() -> bool {
    keeps_failing(noted_starts())
}

/// Call right before a model goes onto the GPU.
pub fn engine_going_on_card() {
    if gpu_engine() == Some(GpuEngine::Hip) {
        happened(HipEvent::GoingOnCard);
    }
}

/// Call when an engine has answered on the GPU.
pub fn engine_worked() {
    if gpu_engine() == Some(GpuEngine::Hip) && !crate::inference::is_processor_only_context() {
        happened(HipEvent::Worked);
    }
}

/// Call when the GPU gave an error where the processor would have worked.
pub fn engine_failed() {
    if gpu_engine() == Some(GpuEngine::Hip) {
        happened(HipEvent::Failed);
    }
}

/// Call when the app closes normally.
pub fn app_closing() {
    happened(HipEvent::AppClosing);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rdna2_3_4_targets_supported_while_polaris_and_rdna1_stay_on_vulkan() {
        assert!(target_supported("gfx1032")); // RX 6600
        assert!(target_supported("GFX1100")); // RX 7900 XTX
        assert!(target_supported("gfx1151")); // Strix Halo
        assert!(target_supported("gfx1201")); // RX 9070 XT

        assert!(!target_supported("gfx803")); // RX 580 Polaris -> Vulkan
        assert!(!target_supported("gfx1010")); // RX 5700 XT RDNA 1 -> Vulkan
        assert!(!target_supported(""));
    }

    #[test]
    fn adapter_name_allowlist_separates_rdna2_plus_from_polaris_and_rdna1() {
        assert!(adapter_name_supported("AMD Radeon RX 6600"));
        assert!(adapter_name_supported("AMD Radeon RX 7900 XTX"));
        assert!(adapter_name_supported("AMD Radeon RX 9070 XT"));
        assert!(adapter_name_supported("AMD Radeon(TM) 8060S Graphics"));
        assert!(adapter_name_supported("AMD Radeon AI PRO R9700"));

        assert!(!adapter_name_supported("Radeon RX 580 Series"));
        assert!(!adapter_name_supported("AMD Radeon RX 5700 XT"));
        assert!(!adapter_name_supported("AMD Radeon RX Vega 64"));
        assert!(!adapter_name_supported("NVIDIA GeForce RTX 4090"));
        assert!(!adapter_name_supported("Intel(R) Arc(TM) Graphics"));
    }

    #[test]
    fn hip_preload_order_loads_amdhip64_before_ggml_hip() {
        let hip_idx = HIP_WINDOWS_PRELOAD_ORDER.iter().position(|&d| d == "amdhip64.dll").unwrap();
        let ggml_idx = HIP_WINDOWS_PRELOAD_ORDER.iter().position(|&d| d == "ggml-hip.dll").unwrap();
        let comgr_idx = HIP_WINDOWS_PRELOAD_ORDER.iter().position(|&d| d == "amd_comgr.dll").unwrap();
        assert!(comgr_idx < hip_idx);
        assert!(hip_idx < ggml_idx);
    }

    #[test]
    fn hip_crash_counter_matches_cuda_safety_semantics() {
        let run = |before: u32, events: &[HipEvent]| -> u32 {
            let (mut s, mut n) = (HipStart::Settled, before);
            for &e in events {
                let (next, upd) = s.after(e, || n);
                s = next;
                n = upd.unwrap_or(n);
            }
            n
        };
        assert_eq!(run(0, &[HipEvent::GoingOnCard]), 1);
        assert_eq!(run(1, &[HipEvent::GoingOnCard, HipEvent::Failed, HipEvent::AppClosing]), 2);
        assert!(keeps_failing(2));
        assert_eq!(run(1, &[HipEvent::GoingOnCard, HipEvent::Worked]), 0);
        assert_eq!(parse_failed_starts("0.1.58 2", "0.1.58"), 2);
        assert_eq!(parse_failed_starts("0.1.58 2", "0.1.59"), 0);
    }
}
