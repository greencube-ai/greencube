//! On-disk KV-cache for the UIA agent's system prompt.
//!
//! Phase 3' optimization #3 (warm-start layer 3). The system prompt
//! prefill is the dominant cold-start cost: ~700 tokens on Llama 3.1 8B
//! takes ~2 minutes on CPU, repeated for every fresh agent session.
//! The system prompt doesn't change between sessions (it's a const
//! string), so prefill it once and save the resulting KV state. Every
//! subsequent session loads that state from disk in ~1-2 seconds and
//! starts from where the system block ended.
//!
//! What's cached: only the system-block chunk
//!   `<|im_start|>system\n{SYSTEM_PROMPT}<|im_end|>\n`
//! The first user turn (task + view + assistant prefix) varies per
//! session and is prefilled fresh on top of the cached system block.
//!
//! Cache key: SHA-style hash over (CACHE_FORMAT_VERSION, system prompt
//! text, model path, model file size, vulkan feature flag). Any change
//! invalidates the cache → miss → re-prefill → re-save. Self-healing.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use llama_cpp_2::{context::LlamaContext, token::LlamaToken};
use tauri::{AppHandle, Manager};

/// Bump manually when ANYTHING about the saved KV layout might change
/// that isn't already captured in the hash inputs — e.g. when we upgrade
/// the llama-cpp-2 crate to a version that changes the file format.
const CACHE_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone)]
pub struct CacheKey(pub String);

#[derive(Debug)]
pub enum LoadOutcome {
    /// Cache hit — KV is now populated as if `token_count` tokens were
    /// just prefilled. Caller sets `n_past = token_count`.
    Hit { token_count: usize },
    /// Cache miss — file absent, format mismatch, or load failure.
    /// Caller should prefill normally and then `save()`.
    Miss { reason: String },
}

/// Derive a stable cache key for the (system prompt × model × build
/// config) combination. Uses SipHash via DefaultHasher (stable across
/// processes, ~64-bit collision resistance — plenty for one user's
/// install).
pub fn key_for(system_prompt: &str, model_path: &str, model_size: u64) -> CacheKey {
    let mut h = DefaultHasher::new();
    CACHE_FORMAT_VERSION.hash(&mut h);
    system_prompt.hash(&mut h);
    model_path.hash(&mut h);
    model_size.hash(&mut h);
    // Vulkan vs CPU build can in principle produce different KV layouts, and
    // so can CUDA vs Vulkan on the same card.
    cfg!(feature = "vulkan").hash(&mut h);
    crate::engine_backends::gpu_engine()
        .map(|engine| engine.label())
        .hash(&mut h);
    CacheKey(format!("{:016x}", h.finish()))
}

/// Resolves to `{app_data_dir}/uia_kv_cache/{hash}.bin`. Creates the
/// parent dir on first call so save() can write immediately.
pub fn cache_file_path(app: &AppHandle, key: &CacheKey) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_data_dir().map(crate::data_dir_override)
        .context("Failed to resolve app_data_dir for UIA KV cache")?
        .join("uia_kv_cache");
    std::fs::create_dir_all(&dir).context("Failed to create UIA KV cache directory")?;
    Ok(dir.join(format!("{}.bin", key.0)))
}

/// Attempt to populate `ctx`'s KV cache from disk. On `Hit`, the context
/// is pre-warmed and the caller should set its `n_past` to the returned
/// token count.
pub fn try_load(ctx: &mut LlamaContext, path: &Path, max_tokens: usize) -> LoadOutcome {
    if !path.exists() {
        return LoadOutcome::Miss {
            reason: "no cache file".to_string(),
        };
    }
    match ctx.state_load_file(path, max_tokens) {
        Ok(tokens) => LoadOutcome::Hit {
            token_count: tokens.len(),
        },
        Err(e) => LoadOutcome::Miss {
            reason: format!("load failed: {e:?}"),
        },
    }
}

/// Save the current KV state (up through `tokens`) to disk. Best-effort
/// — caller should log warnings on failure but keep going; the session
/// works without the cache.
pub fn save(ctx: &LlamaContext, path: &Path, tokens: &[LlamaToken]) -> Result<()> {
    ctx.state_save_file(path, tokens)
        .map_err(|e| anyhow::anyhow!("state_save_file failed: {e:?}"))?;
    drop_stale(path, STALE_AFTER);
    Ok(())
}

/// Every change of engine, prompt or build starts a new file, up to 230 MB, and the old ones stayed for good: 18 files,
/// 1.6 GB, on one PC after six months (14 Dec). One still wanted after this long is simply read again.
const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 3600);

/// Deletes the caches beside `saved` last written longer ago than `age`. Never `saved` itself.
fn drop_stale(saved: &Path, age: std::time::Duration) {
    let Some(entries) = saved.parent().and_then(|dir| std::fs::read_dir(dir).ok()) else { return };
    for path in entries.flatten().map(|entry| entry.path()) {
        let stale = path.extension().is_some_and(|ext| ext == "bin")
            && path != saved
            && path.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|old| old >= age));
        if stale {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_for_is_deterministic() {
        let a = key_for("system prompt", "/models/foo.gguf", 1234);
        let b = key_for("system prompt", "/models/foo.gguf", 1234);
        assert_eq!(a.0, b.0);
        assert_eq!(a.0.len(), 16); // 64-bit hex
    }

    #[test]
    fn key_for_changes_with_prompt() {
        let a = key_for("v1", "/models/foo.gguf", 1234);
        let b = key_for("v2", "/models/foo.gguf", 1234);
        assert_ne!(a.0, b.0);
    }

    #[test]
    fn key_for_changes_with_model_path() {
        let a = key_for("p", "/models/a.gguf", 1234);
        let b = key_for("p", "/models/b.gguf", 1234);
        assert_ne!(a.0, b.0);
    }

    #[test]
    fn key_for_changes_with_model_size() {
        let a = key_for("p", "/models/foo.gguf", 1234);
        let b = key_for("p", "/models/foo.gguf", 5678);
        assert_ne!(a.0, b.0);
    }

    #[test]
    fn only_stale_caches_go() {
        let dir = std::env::temp_dir().join(format!("gc-agent-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| {
            std::fs::write(dir.join(name), "x").unwrap();
            dir.join(name)
        };
        let (saved, other, notes) = (file("new.bin"), file("other.bin"), file("notes.txt"));
        drop_stale(&saved, STALE_AFTER);
        assert!(other.exists(), "written just now");
        drop_stale(&saved, std::time::Duration::ZERO);
        assert!(saved.exists() && notes.exists() && !other.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
