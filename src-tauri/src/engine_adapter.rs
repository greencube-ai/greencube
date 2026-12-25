//! Unified engine adapter abstraction for GreenCube's multi-engine architecture.
//!
//! GreenCube runs whichever inference runtime wins on the user's exact PC:
//! - `LlamaCppNative`: in-process llama.cpp (CPU Clang, Vulkan, CUDA 12.8+, AMD HIP, Intel OpenVINO)
//! - `BasaltSidecar`: downloadable MIT sidecar for NVIDIA Blackwell (RTX 50, sm_120, NVFP4/MXFP8)
//! - `FastFlowLmSidecar`: AMD Ryzen AI XDNA 2 NPU sidecar (Lemonade / FastFlowLM)
//! - `OnnxQnnSidecar`: Qualcomm Snapdragon X Hexagon NPU sidecar (ONNX Runtime GenAI + QNN)
//!
//! Sidecar runtimes always bind strictly to `127.0.0.1` loopback and fall back to
//! `LlamaCppNative` automatically after `SIDECAR_GIVE_UP_AFTER` consecutive failed starts.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// Consecutive failed sidecar starts before transparently falling back to `LlamaCppNative`.
pub const SIDECAR_GIVE_UP_AFTER: u32 = 2;

/// Minimum NVIDIA CUDA compute capability required for Blackwell NVFP4 (`BasaltSidecar`).
pub const BLACKWELL_MIN_CC: (i32, i32) = (12, 0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeKind {
    LlamaCppNative,
    BasaltSidecar,
    FastFlowLmSidecar,
    OnnxQnnSidecar,
}

impl RuntimeKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::LlamaCppNative => "llama_cpp_native",
            Self::BasaltSidecar => "basalt_sidecar",
            Self::FastFlowLmSidecar => "fastflowlm_sidecar",
            Self::OnnxQnnSidecar => "onnx_qnn_sidecar",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingMode {
    Off,
    On,
    /// Engage brief reasoning only when early token entropy / confidence drops.
    AutoConfidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineCapabilities {
    pub supports_gguf: bool,
    pub supports_vision: bool,
    pub supports_tools: bool,
    pub supports_grammar: bool,
    pub supports_speculative: bool,
    pub supports_native_nvfp4: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdapterChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdapterSampling {
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: i32,
    pub seed: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenerateRequest {
    pub messages: Vec<AdapterChatMessage>,
    pub sampling: AdapterSampling,
    pub max_tokens: u32,
    pub stop_sequences: Vec<String>,
    pub thinking_mode: ThinkingMode,
    pub tools_json: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenEvent {
    Content(String),
    Thinking(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenerateStats {
    pub prompt_tokens: u32,
    pub prompt_ms: u64,
    pub generated_tokens: u32,
    pub decode_ms: u64,
    pub speculative_accepted: u32,
    pub speculative_drafted: u32,
    pub runtime: RuntimeKind,
    pub backend_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelLoadSpec {
    pub model_path: PathBuf,
    pub context_size: u32,
    pub kv_cache_type: String,
    pub flash_attention: bool,
    pub moe_cache_mib: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadedModelInfo {
    pub runtime: RuntimeKind,
    pub backend_label: String,
    pub effective_context: u32,
}

/// Core runtime-agnostic interface implemented by both in-process `llama.cpp` and
/// downloadable sidecar engines (Basalt, FastFlowLM, ONNX QNN).
pub trait EngineAdapter: Send + Sync {
    fn kind(&self) -> RuntimeKind;
    fn capabilities(&self) -> EngineCapabilities;
    fn load(&self, spec: &ModelLoadSpec) -> anyhow::Result<LoadedModelInfo>;
    fn unload(&self);
    fn stream_chat(
        &self,
        req: &GenerateRequest,
        cancel: &AtomicBool,
        on_token: &mut dyn FnMut(TokenEvent),
    ) -> anyhow::Result<GenerateStats>;
    fn health_check(&self) -> bool;
}

/// Whether `BasaltSidecar` should be selected for this PC and model.
/// Strictly requires NVIDIA Blackwell (compute capability >= 12.0), a verified `.basalt`
/// model pack, and fewer than `SIDECAR_GIVE_UP_AFTER` consecutive failed starts.
pub fn should_use_basalt(
    nvidia_cc: Option<(i32, i32)>,
    has_verified_basalt_pack: bool,
    failed_starts: u32,
) -> bool {
    has_verified_basalt_pack
        && failed_starts < SIDECAR_GIVE_UP_AFTER
        && nvidia_cc.is_some_and(|cc| cc >= BLACKWELL_MIN_CC)
}

/// Loopback-only JSON configuration emitted for `basalt serve --config <path>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasaltServerConfig {
    pub version: u32,
    pub models: Vec<BasaltModelEntry>,
    pub server: BasaltServerBind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasaltModelEntry {
    pub model: String,
    pub kv: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasaltServerBind {
    pub host: String,
    pub port: u16,
}

impl BasaltServerConfig {
    /// Build a strictly loopback (`127.0.0.1`) Basalt config for a local `.basalt` pack.
    pub fn loopback(model_pack_path: &str, kv_dtype: &str, port: u16) -> anyhow::Result<Self> {
        if model_pack_path.trim().is_empty() {
            anyhow::bail!("basalt model pack path is empty");
        }
        if port < 1024 {
            anyhow::bail!("basalt sidecar port must be unprivileged (>= 1024)");
        }
        let kv = match kv_dtype {
            "int8" | "fp8" | "fp16" | "bf16" => kv_dtype.to_string(),
            _ => "int8".to_string(),
        };
        Ok(Self {
            version: 2,
            models: vec![BasaltModelEntry {
                model: model_pack_path.to_string(),
                kv,
            }],
            server: BasaltServerBind {
                host: "127.0.0.1".to_string(),
                port,
            },
        })
    }

    pub fn to_json_pretty(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basalt_selected_only_on_blackwell_with_pack_and_healthy_starts() {
        // RTX 5090 / 5060 (sm_120) and DGX Spark (sm_121) qualify.
        assert!(should_use_basalt(Some((12, 0)), true, 0));
        assert!(should_use_basalt(Some((12, 1)), true, 1));
        // Older NVIDIA (Ada RTX 4090 = 8.9, Ampere = 8.6, Turing = 7.5) stay on llama.cpp.
        assert!(!should_use_basalt(Some((8, 9)), true, 0));
        assert!(!should_use_basalt(Some((8, 6)), true, 0));
        assert!(!should_use_basalt(None, true, 0));
        // Custom GGUF without a verified .basalt pack stays on llama.cpp.
        assert!(!should_use_basalt(Some((12, 0)), false, 0));
        // Repeated crashes automatically disable Basalt and fall back to llama.cpp.
        assert!(!should_use_basalt(Some((12, 0)), true, SIDECAR_GIVE_UP_AFTER));
    }

    #[test]
    fn basalt_config_pins_loopback_and_sanitizes_kv() {
        let cfg = BasaltServerConfig::loopback("C:\\models\\qwen4-35b-nvfp4.basalt", "int8", 18082)
            .expect("valid loopback config");
        assert_eq!(cfg.server.host, "127.0.0.1");
        assert_eq!(cfg.server.port, 18082);
        assert_eq!(cfg.models[0].kv, "int8");
        let json = cfg.to_json_pretty().unwrap();
        assert!(json.contains("\"host\": \"127.0.0.1\""));
        assert!(json.contains("\"version\": 2"));

        // Unknown KV dtype safely normalizes to int8.
        let fallback = BasaltServerConfig::loopback("m.basalt", "bogus", 18082).unwrap();
        assert_eq!(fallback.models[0].kv, "int8");

        // Privileged port or empty path rejected.
        assert!(BasaltServerConfig::loopback("m.basalt", "int8", 80).is_err());
        assert!(BasaltServerConfig::loopback("   ", "int8", 18082).is_err());
    }
}
