//! Hardware engine pack manifest, disk-budget guards, and backend selection for 0.1.58.
//!
//! Extends GreenCube's dynamic backend pack pattern (CUDA + Vulkan) to cover every PC class
//! without duplicating model files:
//! - NVIDIA GTX 10..RTX 50: `ggml-cuda` pack (full VRAM fit) + optional RTX 50 Basalt sidecar.
//! - AMD Radeon RDNA 2/3/3.5/4: portable `ggml-hip` pack guarded by `hip_check.rs`.
//! - Intel Core Ultra / Arc: `ggml-openvino` iGPU pack, strictly gated by our real Core Ultra 5
//!   125U measurements (2.34x faster long prefill, 33% slower dense decode, ~1.6 GB compiled
//!   cache per model, Meteor Lake NPU 3720 blocked after 0xC0000005 crash).
//! - Snapdragon X Windows ARM64: ~17 MB `ggml-opencl` Adreno GPU pack.
//! - Everything else (and any pack after 2 consecutive startup failures): bundled Vulkan.

use crate::engine_adapter::should_use_basalt;
use crate::hip_check::{target_supported, HIP_GIVE_UP_AFTER};
use serde::{Deserialize, Serialize};

/// Number of consecutive crashes/failed starts before a hardware pack auto-falls back to Vulkan.
pub const PACK_GIVE_UP_AFTER: u32 = HIP_GIVE_UP_AFTER;

/// Multiplier covering zip download + unpacked files + safety headroom (matches `engine_backends.rs`).
pub const PACK_DISK_MULTIPLIER: u64 = 4;

/// Extra compiled-graph cache budget for OpenVINO iGPU (measured ~1,570 MB on Core Ultra 5 125U).
pub const OPENVINO_GRAPH_CACHE_MIB: u64 = 1_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardwarePackKind {
    NvidiaCuda,
    NvidiaBasaltBlackwell,
    AmdHip,
    IntelOpenVinoGpu,
    SnapdragonOpenClAdreno,
}

impl HardwarePackKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::NvidiaCuda => "CUDA",
            Self::NvidiaBasaltBlackwell => "Basalt NVFP4",
            Self::AmdHip => "AMD HIP",
            Self::IntelOpenVinoGpu => "Intel OpenVINO GPU",
            Self::SnapdragonOpenClAdreno => "Snapdragon OpenCL Adreno",
        }
    }

    pub fn entry_library_windows(self) -> &'static str {
        match self {
            Self::NvidiaCuda => "ggml-cuda.dll",
            Self::NvidiaBasaltBlackwell => "basalt-server.exe",
            Self::AmdHip => "ggml-hip.dll",
            Self::IntelOpenVinoGpu => "ggml-openvino.dll",
            Self::SnapdragonOpenClAdreno => "ggml-opencl.dll",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDownloadSpec {
    pub kind: HardwarePackKind,
    /// Folder name under `models/engines/`, ending with `llama-cpp-sys-2-<version>` for ABI lock
    /// on ggml backend packs.
    pub folder: String,
    pub sha256: String,
    pub zip_bytes: u64,
    pub extra_cache_mib: u64,
}

impl PackDownloadSpec {
    pub fn required_disk_bytes(&self) -> u64 {
        self.zip_bytes
            .saturating_mul(PACK_DISK_MULTIPLIER)
            .saturating_add(self.extra_cache_mib.saturating_mul(1024 * 1024))
    }

    pub fn has_enough_disk(&self, free_disk_bytes: u64) -> bool {
        free_disk_bytes >= self.required_disk_bytes()
    }

    pub fn has_valid_sha256(&self) -> bool {
        self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    }
}

/// Verify a ggml backend pack folder matches the exact `llama-cpp-sys-2` version in `Cargo.lock`.
pub fn matches_llama_cpp_sys_version(folder: &str, llama_cpp_sys_version: &str) -> bool {
    !llama_cpp_sys_version.is_empty()
        && folder.ends_with(&format!("llama-cpp-sys-2-{llama_cpp_sys_version}"))
}

/// Intel NPU generations known to crash `ggml-openvino` on Windows (measured 0xC0000005 on
/// Meteor Lake NPU 3720 with b13604 + OpenVINO 2026.5.1). Always kept off by default.
pub fn is_intel_npu_blocked(npu_arch: &str) -> bool {
    let norm = npu_arch.trim().to_ascii_lowercase();
    norm.is_empty() || norm.contains("3720") || norm.contains("mtl") || norm.contains("meteor")
}

#[derive(Debug, Clone, Default)]
pub struct HardwareProbe {
    pub is_arm64_windows: bool,
    pub has_snapdragon_adreno: bool,
    pub nvidia_cc: Option<(i32, i32)>,
    pub nvidia_driver_ok: bool,
    pub amd_gfx_target: Option<String>,
    pub intel_gpu_present: bool,
    pub intel_npu_arch: Option<String>,
    pub free_disk_bytes: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ModelLoadHint {
    pub fits_all_layers_in_vram: bool,
    pub is_recurrent_hybrid: bool,
    pub is_long_prompt_heavy: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct InstalledPacks {
    pub cuda_installed: bool,
    pub cuda_failed_starts: u32,
    pub basalt_installed: bool,
    pub basalt_failed_starts: u32,
    pub hip_installed: bool,
    pub hip_failed_starts: u32,
    pub openvino_installed: bool,
    pub openvino_failed_starts: u32,
    pub adreno_installed: bool,
    pub adreno_failed_starts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackDecision {
    /// `None` means stay on the bundled Vulkan backend (zero extra download, safe fallback).
    pub selected: Option<HardwarePackKind>,
    pub reason: String,
    pub fallback_backend: &'static str,
}

/// Choose the optimal hardware engine pack for this PC and model, falling back cleanly to Vulkan
/// whenever a pack is missing, unsupported, tight on disk, or failed twice in a row.
pub fn select_hardware_pack(
    hw: &HardwareProbe,
    model: &ModelLoadHint,
    packs: &InstalledPacks,
) -> PackDecision {
    // 1. NVIDIA discrete GPUs
    if let Some((major, minor)) = hw.nvidia_cc {
        if model.fits_all_layers_in_vram
            && should_use_basalt(
                Some((major, minor)),
                packs.basalt_installed,
                packs.basalt_failed_starts,
            )
        {
            return PackDecision {
                selected: Some(HardwarePackKind::NvidiaBasaltBlackwell),
                reason: format!(
                    "RTX 50 Blackwell (sm_{major}{minor}) with healthy Basalt NVFP4 pack"
                ),
                fallback_backend: "cuda",
            };
        }

        if !model.fits_all_layers_in_vram {
            return PackDecision {
                selected: None,
                reason: "partial GPU offload fits more layers on Vulkan than CUDA".into(),
                fallback_backend: "vulkan",
            };
        }

        if hw.nvidia_driver_ok
            && packs.cuda_installed
            && packs.cuda_failed_starts < PACK_GIVE_UP_AFTER
        {
            return PackDecision {
                selected: Some(HardwarePackKind::NvidiaCuda),
                reason: format!("NVIDIA sm_{major}{minor} full VRAM fit with healthy CUDA pack"),
                fallback_backend: "vulkan",
            };
        }

        return PackDecision {
            selected: None,
            reason: "NVIDIA CUDA pack unavailable, old driver, or tripped crash guard; using Vulkan"
                .into(),
            fallback_backend: "vulkan",
        };
    }

    // 2. AMD Radeon discrete/integrated GPUs
    if let Some(ref gfx) = hw.amd_gfx_target {
        if !target_supported(gfx) {
            return PackDecision {
                selected: None,
                reason: format!("AMD target {gfx} is Polaris/RDNA1 or unlisted; staying on Vulkan"),
                fallback_backend: "vulkan",
            };
        }
        if packs.hip_installed && packs.hip_failed_starts < PACK_GIVE_UP_AFTER {
            return PackDecision {
                selected: Some(HardwarePackKind::AmdHip),
                reason: format!("AMD {gfx} allowlisted with healthy portable HIP pack"),
                fallback_backend: "vulkan",
            };
        }
        return PackDecision {
            selected: None,
            reason: format!("AMD {gfx} HIP pack missing or tripped crash guard; staying on Vulkan"),
            fallback_backend: "vulkan",
        };
    }

    // 3. Snapdragon X ARM64 Windows laptops (Adreno OpenCL)
    if hw.is_arm64_windows && hw.has_snapdragon_adreno {
        if packs.adreno_installed && packs.adreno_failed_starts < PACK_GIVE_UP_AFTER {
            return PackDecision {
                selected: Some(HardwarePackKind::SnapdragonOpenClAdreno),
                reason: "Snapdragon Windows ARM64 with healthy OpenCL Adreno pack".into(),
                fallback_backend: "cpu",
            };
        }
        return PackDecision {
            selected: None,
            reason: "Snapdragon Adreno pack missing or failed; falling back to Vulkan/CPU".into(),
            fallback_backend: "cpu",
        };
    }

    // 4. Intel Core Ultra / Arc GPUs
    if hw.intel_gpu_present {
        let min_cache_bytes = OPENVINO_GRAPH_CACHE_MIB * 1024 * 1024 * 2;
        if packs.openvino_installed
            && packs.openvino_failed_starts < PACK_GIVE_UP_AFTER
            && hw.free_disk_bytes >= min_cache_bytes
            && (model.is_long_prompt_heavy || model.is_recurrent_hybrid)
        {
            return PackDecision {
                selected: Some(HardwarePackKind::IntelOpenVinoGpu),
                reason: "Intel iGPU/Arc with OpenVINO pack selected for long-prompt/hybrid prefill win"
                    .into(),
                fallback_backend: "vulkan",
            };
        }
        return PackDecision {
            selected: None,
            reason: "Intel iGPU/Arc stays on bundled Vulkan for faster dense decode and zero graph-compile pause"
                .into(),
            fallback_backend: "vulkan",
        };
    }

    PackDecision {
        selected: None,
        reason: "no vendor pack matched; using bundled Vulkan/CPU".into(),
        fallback_backend: "vulkan",
    }
}

/// Official prebuilt `llama.cpp b13604` Windows hardware backend packs verified on 25 Dec 2026.
/// Each pack is matched by ABI folder suffix (`llama-cpp-sys-2-0.1.162-b13604`) and downloaded
/// on demand only when `select_hardware_pack` approves it for the user's GPU and disk budget.
pub fn b13604_pack_catalog() -> Vec<PackDownloadSpec> {
    vec![
        PackDownloadSpec {
            kind: HardwarePackKind::AmdHip,
            folder: "rocm-10.0-llama-cpp-sys-2-0.1.162-b13604".into(),
            sha256: String::new(),
            zip_bytes: 460_543_595,
            extra_cache_mib: 0,
        },
        PackDownloadSpec {
            kind: HardwarePackKind::SnapdragonOpenClAdreno,
            folder: "opencl-adreno-arm64-llama-cpp-sys-2-0.1.162-b13604".into(),
            sha256: String::new(),
            zip_bytes: 16_888_003,
            extra_cache_mib: 0,
        },
        PackDownloadSpec {
            kind: HardwarePackKind::IntelOpenVinoGpu,
            folder: "openvino-2026.5.1-llama-cpp-sys-2-0.1.162-b13604".into(),
            sha256: String::new(),
            zip_bytes: 110_684_823,
            extra_cache_mib: OPENVINO_GRAPH_CACHE_MIB,
        },
    ]
}

/// Look up the catalog download spec for a given pack kind if one is configured and fits free disk.
pub fn catalog_pack_if_disk_allows(
    kind: HardwarePackKind,
    free_disk_bytes: u64,
) -> Option<PackDownloadSpec> {
    b13604_pack_catalog()
        .into_iter()
        .find(|spec| spec.kind == kind && spec.has_enough_disk(free_disk_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtx_50_blackwell_prefers_basalt_then_cuda_then_vulkan() {
        let hw = HardwareProbe {
            nvidia_cc: Some((12, 0)),
            nvidia_driver_ok: true,
            ..Default::default()
        };
        let fits = ModelLoadHint {
            fits_all_layers_in_vram: true,
            ..Default::default()
        };
        let both = InstalledPacks {
            cuda_installed: true,
            basalt_installed: true,
            ..Default::default()
        };
        assert_eq!(
            select_hardware_pack(&hw, &fits, &both).selected,
            Some(HardwarePackKind::NvidiaBasaltBlackwell)
        );

        let basalt_crashed = InstalledPacks {
            basalt_failed_starts: 2,
            ..both
        };
        assert_eq!(
            select_hardware_pack(&hw, &fits, &basalt_crashed).selected,
            Some(HardwarePackKind::NvidiaCuda)
        );

        let partial = ModelLoadHint {
            fits_all_layers_in_vram: false,
            ..Default::default()
        };
        assert_eq!(select_hardware_pack(&hw, &partial, &both).selected, None);
    }

    #[test]
    fn amd_rdna_uses_hip_while_polaris_and_rdna1_stay_on_vulkan() {
        let packs = InstalledPacks {
            hip_installed: true,
            ..Default::default()
        };
        let model = ModelLoadHint::default();

        let rdna3 = HardwareProbe {
            amd_gfx_target: Some("gfx1100".into()),
            ..Default::default()
        };
        assert_eq!(
            select_hardware_pack(&rdna3, &model, &packs).selected,
            Some(HardwarePackKind::AmdHip)
        );

        let polaris = HardwareProbe {
            amd_gfx_target: Some("gfx803".into()),
            ..Default::default()
        };
        assert_eq!(select_hardware_pack(&polaris, &model, &packs).selected, None);

        let rdna1 = HardwareProbe {
            amd_gfx_target: Some("gfx1010".into()),
            ..Default::default()
        };
        assert_eq!(select_hardware_pack(&rdna1, &model, &packs).selected, None);

        let hip_crashed = InstalledPacks {
            hip_installed: true,
            hip_failed_starts: PACK_GIVE_UP_AFTER,
            ..Default::default()
        };
        assert_eq!(select_hardware_pack(&rdna3, &model, &hip_crashed).selected, None);
    }

    #[test]
    fn intel_keeps_vulkan_for_dense_chat_and_blocks_meteor_lake_npu() {
        assert!(is_intel_npu_blocked("3720"));
        assert!(is_intel_npu_blocked("NPU 3720"));
        assert!(is_intel_npu_blocked("Meteor Lake"));
        assert!(!is_intel_npu_blocked("4000"));

        let hw = HardwareProbe {
            intel_gpu_present: true,
            intel_npu_arch: Some("3720".into()),
            free_disk_bytes: 20 * 1024 * 1024 * 1024,
            ..Default::default()
        };
        let packs = InstalledPacks {
            openvino_installed: true,
            ..Default::default()
        };

        // Dense chat (like Gemma E2B) stays on Vulkan (+49% faster decode, 0s compile).
        let dense = ModelLoadHint {
            fits_all_layers_in_vram: true,
            is_recurrent_hybrid: false,
            is_long_prompt_heavy: false,
        };
        assert_eq!(select_hardware_pack(&hw, &dense, &packs).selected, None);

        // Long-prompt or hybrid-recurrent workload can use OpenVINO GPU when disk allows.
        let long_doc = ModelLoadHint {
            fits_all_layers_in_vram: true,
            is_recurrent_hybrid: true,
            is_long_prompt_heavy: true,
        };
        assert_eq!(
            select_hardware_pack(&hw, &long_doc, &packs).selected,
            Some(HardwarePackKind::IntelOpenVinoGpu)
        );

        // Tight SSD stays on Vulkan so OpenVINO's 1.6 GB graph cache never fills C:.
        let tight_disk = HardwareProbe {
            free_disk_bytes: 1_000_000_000,
            ..hw
        };
        assert_eq!(
            select_hardware_pack(&tight_disk, &long_doc, &packs).selected,
            None
        );
    }

    #[test]
    fn snapdragon_arm64_selects_adreno_opencl_pack() {
        let hw = HardwareProbe {
            is_arm64_windows: true,
            has_snapdragon_adreno: true,
            ..Default::default()
        };
        let packs = InstalledPacks {
            adreno_installed: true,
            ..Default::default()
        };
        assert_eq!(
            select_hardware_pack(&hw, &ModelLoadHint::default(), &packs).selected,
            Some(HardwarePackKind::SnapdragonOpenClAdreno)
        );
    }

    #[test]
    fn abi_version_and_disk_budget_guards_work() {
        assert!(matches_llama_cpp_sys_version(
            "openvino-2026.5.1-llama-cpp-sys-2-0.1.162-b13604",
            "0.1.162-b13604"
        ));
        assert!(!matches_llama_cpp_sys_version(
            "openvino-2026.5.1-llama-cpp-sys-2-0.1.160-b13500",
            "0.1.162-b13604"
        ));

        let ov = PackDownloadSpec {
            kind: HardwarePackKind::IntelOpenVinoGpu,
            folder: "openvino-2026.5.1-llama-cpp-sys-2-0.1.162-b13604".into(),
            sha256: "a".repeat(64),
            zip_bytes: 110_700_000,
            extra_cache_mib: OPENVINO_GRAPH_CACHE_MIB,
        };
        assert!(ov.has_valid_sha256());
        assert!(!ov.has_enough_disk(1_000_000_000));
        assert!(ov.has_enough_disk(3_000_000_000));
    }

    #[test]
    fn b13604_pack_catalog_enforces_abi_and_disk_guards() {
        let catalog = b13604_pack_catalog();
        assert_eq!(catalog.len(), 3);
        for spec in &catalog {
            assert!(matches_llama_cpp_sys_version(&spec.folder, "0.1.162-b13604"));
            assert!(spec.zip_bytes > 0);
        }
        // Snapdragon pack (~17 MB * 4 = ~68 MB) fits on 1 GB free disk, AMD HIP (~460 MB * 4 = ~1.84 GB) does not.
        assert!(catalog_pack_if_disk_allows(HardwarePackKind::SnapdragonOpenClAdreno, 1_000_000_000).is_some());
        assert!(catalog_pack_if_disk_allows(HardwarePackKind::AmdHip, 1_000_000_000).is_none());
        assert!(catalog_pack_if_disk_allows(HardwarePackKind::AmdHip, 3_000_000_000).is_some());
        assert!(catalog_pack_if_disk_allows(HardwarePackKind::IntelOpenVinoGpu, 1_000_000_000).is_none());
        assert!(catalog_pack_if_disk_allows(HardwarePackKind::IntelOpenVinoGpu, 3_000_000_000).is_some());
    }
}
