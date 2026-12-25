//! Portable AMD HIP (ROCm 7.x) engine pack eligibility, DLL isolation order,
//! and crash-counter fallback mirroring `cuda_check.rs`.
//!
//! Why portable DLL isolation matters on Windows:
//! AMD Radeon Adrenalin installs a driver copy of `amdhip64.dll` in `C:\Windows\System32`.
//! Pre-loading our pack's own DLLs in `HIP_WINDOWS_PRELOAD_ORDER` by full path before
//! loading `ggml-hip.dll` ensures Windows binds to our version-matched portable runtime
//! instead of crashing on a mismatched System32 copy.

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

/// Exact dependency preload sequence inside `C:\models\engines\hip7-*\` on Windows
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

/// Parse persisted `<app_version> <count>` crash-counter file; resets on app update.
pub fn parse_failed_starts(noted: &str, app_version: &str) -> u32 {
    let mut parts = noted.split_whitespace();
    if parts.next() != Some(app_version) {
        return 0;
    }
    parts.next().and_then(|c| c.parse().ok()).unwrap_or(0)
}

/// Whether HIP should be skipped in favor of Vulkan based on crash history.
pub fn keeps_failing(failed_starts: u32) -> bool {
    failed_starts >= HIP_GIVE_UP_AFTER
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
