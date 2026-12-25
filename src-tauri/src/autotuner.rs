//! 5-second on-device Auto-Tuner and strictly opt-in anonymous benchmark sharing.
//!
//! Auto-Tuner probes the top 2-4 viable backend/KV/FA/thread setups for the user's
//! exact PC class on first model load (or after an engine/driver update) and caches
//! the mathematical winner locally.
//!
//! Anonymous benchmark sharing is strictly OFF by default. When a user opts in,
//! `AnonymousBenchmarkPayload::preview_json()` shows the exact ~450-byte allowlisted
//! hardware + tok/s payload before anything leaves the machine. Prompts, chats,
//! account IDs, emails, paths, and private custom GGUF filenames are never included.

use crate::engine_adapter::RuntimeKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Schema version for the Local AI Index opt-in benchmark ingest endpoint.
pub const BENCHMARK_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardwareClass {
    /// Discrete NVIDIA GPU where the model fits cleanly in VRAM.
    NvidiaFits,
    /// Discrete NVIDIA GPU with tight VRAM (partial offload or MoE spill).
    NvidiaTight,
    /// Discrete AMD Radeon GPU (RDNA 1/2/3/4).
    AmdDiscrete,
    /// Intel Core Ultra integrated Arc or discrete Arc Battlemage/Alchemist.
    IntelUltraOrArc,
    /// Processor-only PC (no usable discrete/integrated GPU acceleration).
    CpuOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateProfile {
    pub id: String,
    pub runtime: RuntimeKind,
    pub backend: String,
    pub kv_cache_type: String,
    pub flash_attention: bool,
    pub threads: u32,
    pub speculative_method: String,
    pub moe_cache_mib: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeOutcome {
    pub profile: CandidateProfile,
    pub prefill_tok_s: f64,
    pub decode_tok_s: f64,
    pub load_ms: u64,
}

/// Generate the compact candidate matrix (at most 4 setups) to micro-probe on this PC.
pub fn candidate_matrix(
    hw_class: HardwareClass,
    physical_cores: u32,
    has_hip_pack: bool,
    has_openvino: bool,
    has_basalt_pack: bool,
    has_gpu_drafter: bool,
    moe_spare_vram_mib: u32,
) -> Vec<CandidateProfile> {
    let base_threads = physical_cores.saturating_sub(1).max(2);
    let pcore_threads = (physical_cores / 2).max(4).min(base_threads);
    let spec = if has_gpu_drafter { "auto" } else { "none" }.to_string();

    match hw_class {
        HardwareClass::NvidiaFits => {
            let mut out = vec![
                CandidateProfile {
                    id: "cuda_q8_fa1".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "cuda".into(),
                    kv_cache_type: "q8_0".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: spec.clone(),
                    moe_cache_mib: 0,
                },
                CandidateProfile {
                    id: "cuda_f16_fa1".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "cuda".into(),
                    kv_cache_type: "f16".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: spec,
                    moe_cache_mib: 0,
                },
            ];
            if has_basalt_pack {
                out.push(CandidateProfile {
                    id: "basalt_nvfp4".into(),
                    runtime: RuntimeKind::BasaltSidecar,
                    backend: "basalt_nvfp4".into(),
                    kv_cache_type: "int8".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: "native".into(),
                    moe_cache_mib: 0,
                });
            }
            out
        }
        HardwareClass::NvidiaTight => vec![
            CandidateProfile {
                id: "cuda_moecache_q8".into(),
                runtime: RuntimeKind::LlamaCppNative,
                backend: "cuda".into(),
                kv_cache_type: "q8_0".into(),
                flash_attention: true,
                threads: base_threads,
                speculative_method: "none".into(),
                moe_cache_mib: moe_spare_vram_mib,
            },
            CandidateProfile {
                id: "vulkan_q8_fa1".into(),
                runtime: RuntimeKind::LlamaCppNative,
                backend: "vulkan".into(),
                kv_cache_type: "q8_0".into(),
                flash_attention: true,
                threads: base_threads,
                speculative_method: "none".into(),
                moe_cache_mib: 0,
            },
            CandidateProfile {
                id: "vulkan_f16_fa0".into(),
                runtime: RuntimeKind::LlamaCppNative,
                backend: "vulkan".into(),
                kv_cache_type: "f16".into(),
                flash_attention: false,
                threads: base_threads,
                speculative_method: "none".into(),
                moe_cache_mib: 0,
            },
        ],
        HardwareClass::AmdDiscrete => {
            // Pawel's RX 5700 XT measurements showed Vulkan F16 + FA OFF beating Q8 + FA ON
            // by 16-60% on RDNA; always probe both alongside Portable HIP when installed.
            let mut out = vec![
                CandidateProfile {
                    id: "amd_vulkan_f16_fa0".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "vulkan".into(),
                    kv_cache_type: "f16".into(),
                    flash_attention: false,
                    threads: base_threads,
                    speculative_method: spec.clone(),
                    moe_cache_mib: 0,
                },
                CandidateProfile {
                    id: "amd_vulkan_q8_fa1".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "vulkan".into(),
                    kv_cache_type: "q8_0".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: spec.clone(),
                    moe_cache_mib: 0,
                },
            ];
            if has_hip_pack {
                out.push(CandidateProfile {
                    id: "amd_hip_q8_fa1".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "hip".into(),
                    kv_cache_type: "q8_0".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: spec,
                    moe_cache_mib: moe_spare_vram_mib,
                });
            }
            out
        }
        HardwareClass::IntelUltraOrArc => {
            let mut out = vec![
                CandidateProfile {
                    id: "intel_cpu_clang".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "cpu".into(),
                    kv_cache_type: "q8_0".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: "mtp_if_ram".into(),
                    moe_cache_mib: 0,
                },
                CandidateProfile {
                    id: "intel_vulkan_f16_fa0".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "vulkan".into(),
                    kv_cache_type: "f16".into(),
                    flash_attention: false,
                    threads: base_threads,
                    speculative_method: "none".into(),
                    moe_cache_mib: 0,
                },
                CandidateProfile {
                    id: "intel_vulkan_q8_fa1".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "vulkan".into(),
                    kv_cache_type: "q8_0".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: "none".into(),
                    moe_cache_mib: 0,
                },
            ];
            if has_openvino {
                out.push(CandidateProfile {
                    id: "intel_openvino".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "openvino".into(),
                    kv_cache_type: "q8_0".into(),
                    flash_attention: true,
                    threads: base_threads,
                    speculative_method: "none".into(),
                    moe_cache_mib: 0,
                });
            }
            out
        }
        HardwareClass::CpuOnly => {
            let mut out = vec![CandidateProfile {
                id: "cpu_all_minus_one".into(),
                runtime: RuntimeKind::LlamaCppNative,
                backend: "cpu".into(),
                kv_cache_type: "q8_0".into(),
                flash_attention: true,
                threads: base_threads,
                speculative_method: "mtp_if_ram".into(),
                moe_cache_mib: 0,
            }];
            if pcore_threads != base_threads {
                out.push(CandidateProfile {
                    id: "cpu_pcores".into(),
                    runtime: RuntimeKind::LlamaCppNative,
                    backend: "cpu".into(),
                    kv_cache_type: "q8_0".into(),
                    flash_attention: true,
                    threads: pcore_threads,
                    speculative_method: "mtp_if_ram".into(),
                    moe_cache_mib: 0,
                });
            }
            out
        }
    }
}

/// Interactive responsiveness score: weights decode speed (70%) while still rewarding
/// big prompt-reading gains (30%, scaled by 1/10 since prefill is ~10x faster than decode).
pub fn composite_score(decode_tok_s: f64, prefill_tok_s: f64) -> f64 {
    if !decode_tok_s.is_finite() || !prefill_tok_s.is_finite() || decode_tok_s <= 0.0 {
        return 0.0;
    }
    0.70 * decode_tok_s + 0.30 * (prefill_tok_s.max(0.0) / 10.0)
}

/// Pick the highest-scoring valid probe outcome.
pub fn pick_winner(outcomes: &[ProbeOutcome]) -> Option<&ProbeOutcome> {
    outcomes
        .iter()
        .filter(|o| composite_score(o.decode_tok_s, o.prefill_tok_s) > 0.0)
        .max_by(|a, b| {
            composite_score(a.decode_tok_s, a.prefill_tok_s)
                .total_cmp(&composite_score(b.decode_tok_s, b.prefill_tok_s))
        })
}

/// Cache key that automatically invalidates whenever the driver, engine, or model file changes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProfileCacheKey {
    pub hw_fingerprint: String,
    pub driver_version: String,
    pub engine_version: String,
    pub model_filename: String,
    pub model_bytes: u64,
}

impl ProfileCacheKey {
    pub fn as_storage_key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.hw_fingerprint,
            self.driver_version,
            self.engine_version,
            self.model_filename,
            self.model_bytes
        )
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TunedProfileCache {
    pub entries: BTreeMap<String, ProbeOutcome>,
}

impl TunedProfileCache {
    pub fn get(&self, key: &ProfileCacheKey) -> Option<&ProbeOutcome> {
        self.entries.get(&key.as_storage_key())
    }

    pub fn insert(&mut self, key: &ProfileCacheKey, winner: ProbeOutcome) {
        self.entries.insert(key.as_storage_key(), winner);
    }
}

/// Strict allowlist payload for optional, opt-in anonymous benchmark sharing to the
/// Local AI Index. Contains ZERO prompts, chats, emails, account IDs, file paths,
/// hostnames, or custom user filenames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnonymousBenchmarkPayload {
    pub schema_version: u32,
    pub greencube_version: String,
    pub os: String,
    pub os_arch: String,
    pub cpu_model: String,
    pub cpu_threads_used: u32,
    pub ram_gb: u64,
    pub gpu_vendor: String,
    pub gpu_model: String,
    pub gpu_vram_gb: u64,
    pub gpu_is_integrated: bool,
    pub model_id: String,
    pub model_quant: String,
    pub runtime: RuntimeKind,
    pub backend: String,
    pub kv_cache_type: String,
    pub flash_attention: bool,
    pub speculative_method: String,
    pub moe_cache_mib: u32,
    pub context_size: u32,
    pub prefill_tok_s: f64,
    pub decode_tok_s: f64,
    pub load_ms: u64,
}

/// Scrub private user GGUF filenames so they NEVER appear in shared telemetry.
/// Catalog models use their public `catalog_id`; custom models collapse to
/// `custom-<arch>-<params>b` with zero filename leakage.
pub fn sanitize_model_id_for_sharing(
    catalog_id: Option<&str>,
    gguf_arch: &str,
    params_billions: f32,
) -> String {
    if let Some(id) = catalog_id.filter(|s| !s.trim().is_empty()) {
        return id.trim().to_string();
    }
    let clean_arch: String = gguf_arch
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(24)
        .collect();
    let arch = if clean_arch.is_empty() { "unknown" } else { &clean_arch };
    let size = (params_billions.max(0.0) * 10.0).round() / 10.0;
    format!("custom-{arch}-{size:.1}b")
}

impl AnonymousBenchmarkPayload {
    /// Exact JSON preview shown to the user before they opt in to share.
    pub fn preview_json(&self) -> anyhow::Result<String> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Reject obviously corrupt or out-of-range measurements before upload.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.schema_version != BENCHMARK_SCHEMA_VERSION {
            anyhow::bail!("unexpected benchmark schema version {}", self.schema_version);
        }
        if !self.decode_tok_s.is_finite() || self.decode_tok_s <= 0.0 || self.decode_tok_s > 5_000.0 {
            anyhow::bail!("decode_tok_s out of valid range: {}", self.decode_tok_s);
        }
        if !self.prefill_tok_s.is_finite() || self.prefill_tok_s < 0.0 || self.prefill_tok_s > 100_000.0 {
            anyhow::bail!("prefill_tok_s out of valid range: {}", self.prefill_tok_s);
        }
        if self.model_id.contains('\\') || self.model_id.contains('/') || self.model_id.contains('@') {
            anyhow::bail!("model_id must never contain paths or emails");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amd_matrix_always_tests_f16_fa_off_and_includes_hip_when_installed() {
        let with_hip = candidate_matrix(HardwareClass::AmdDiscrete, 12, true, false, false, true, 4096);
        assert_eq!(with_hip.len(), 3);
        assert!(with_hip.iter().any(|p| p.backend == "vulkan" && p.kv_cache_type == "f16" && !p.flash_attention));
        assert!(with_hip.iter().any(|p| p.backend == "hip" && p.moe_cache_mib == 4096));

        let without_hip = candidate_matrix(HardwareClass::AmdDiscrete, 12, false, false, false, false, 0);
        assert_eq!(without_hip.len(), 2);
        assert!(without_hip.iter().all(|p| p.backend == "vulkan"));
    }

    #[test]
    fn nvidia_matrix_includes_basalt_only_when_pack_available() {
        let rtx50 = candidate_matrix(HardwareClass::NvidiaFits, 16, false, false, true, true, 0);
        assert!(rtx50.iter().any(|p| p.runtime == RuntimeKind::BasaltSidecar));
        let rtx40 = candidate_matrix(HardwareClass::NvidiaFits, 16, false, false, false, true, 0);
        assert!(rtx40.iter().all(|p| p.runtime == RuntimeKind::LlamaCppNative));
    }

    #[test]
    fn winner_selection_and_cache_invalidation_work() {
        let profiles = candidate_matrix(HardwareClass::AmdDiscrete, 8, true, false, false, false, 0);
        let outcomes = vec![
            ProbeOutcome { profile: profiles[0].clone(), prefill_tok_s: 320.0, decode_tok_s: 42.0, load_ms: 1200 },
            ProbeOutcome { profile: profiles[1].clone(), prefill_tok_s: 300.0, decode_tok_s: 28.0, load_ms: 1200 },
            ProbeOutcome { profile: profiles[2].clone(), prefill_tok_s: 480.0, decode_tok_s: 45.0, load_ms: 1400 },
        ];
        let win = pick_winner(&outcomes).unwrap().clone();
        assert_eq!(win.profile.backend, "hip");

        let mut cache = TunedProfileCache::default();
        let k1 = ProfileCacheKey {
            hw_fingerprint: "rx7900xtx".into(),
            driver_version: "26.12.1".into(),
            engine_version: "0.1.162-b13604".into(),
            model_filename: "Qwen3.5-4B-Q4_K_M.gguf".into(),
            model_bytes: 2_740_000_000,
        };
        cache.insert(&k1, win);
        assert!(cache.get(&k1).is_some());

        // Driver update automatically invalidates the cached profile.
        let mut k2 = k1.clone();
        k2.driver_version = "27.1.0".into();
        assert!(cache.get(&k2).is_none());
    }

    #[test]
    fn anonymous_payload_scrubs_custom_filenames_and_rejects_pii_or_paths() {
        assert_eq!(sanitize_model_id_for_sharing(Some("qwen3.5-4b"), "qwen35", 4.0), "qwen3.5-4b");
        assert_eq!(
            sanitize_model_id_for_sharing(None, "qwen35", 7.82),
            "custom-qwen35-7.8b"
        );

        let mut payload = AnonymousBenchmarkPayload {
            schema_version: BENCHMARK_SCHEMA_VERSION,
            greencube_version: "0.1.58".into(),
            os: "windows".into(),
            os_arch: "x86_64".into(),
            cpu_model: "Intel Core Ultra 5 125U".into(),
            cpu_threads_used: 11,
            ram_gb: 16,
            gpu_vendor: "nvidia".into(),
            gpu_model: "RTX 3060".into(),
            gpu_vram_gb: 12,
            gpu_is_integrated: false,
            model_id: sanitize_model_id_for_sharing(None, "gemma4", 12.0),
            model_quant: "IQ4_XS".into(),
            runtime: RuntimeKind::LlamaCppNative,
            backend: "cuda_12_8".into(),
            kv_cache_type: "q8_0".into(),
            flash_attention: true,
            speculative_method: "draft_dflash".into(),
            moe_cache_mib: 0,
            context_size: 32768,
            prefill_tok_s: 412.5,
            decode_tok_s: 62.4,
            load_ms: 2100,
        };
        let preview = payload.preview_json().expect("valid preview JSON");
        assert!(preview.contains("\"model_id\": \"custom-gemma4-12.0b\""));
        assert!(!preview.contains("email"));
        assert!(!preview.contains("user_id"));

        // Paths or emails in model_id are refused.
        payload.model_id = "C:\\Users\\secret\\corp.gguf".into();
        assert!(payload.validate().is_err());
        payload.model_id = "person@example.com".into();
        assert!(payload.validate().is_err());
    }
}
