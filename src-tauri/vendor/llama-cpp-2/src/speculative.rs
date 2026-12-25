//! Experimental wrappers for llama.cpp speculative decoding helpers.

use crate::context::LlamaContext;
use crate::llama_batch::LlamaBatch;
use crate::model::LlamaModel;
use crate::ptr::Ptr;
use crate::status_is_ok;
use crate::token::LlamaToken;
use std::ffi::CString;
use std::path::Path;

/// Speculative decoding method supported by llama.cpp's common speculative layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SpeculativeKind {
    /// Standalone small draft model with matching vocabulary.
    Simple = 0,
    /// Multi-Token Prediction (MTP) shared-KV companion head (Gemma 4, Qwen 3.5/4).
    Mtp = 1,
    /// DFlash block-diffusion parallel drafter.
    DFlash = 2,
    /// DFlash2 block-diffusion drafter with selector.
    DFlash2 = 3,
    /// DSpark (DFlash + Markov head).
    DSpark = 4,
    /// LiliCorr (DFlash + scorer).
    LiliCorr = 5,
    /// EAGLE-3 hidden-state draft head.
    Eagle3 = 6,
}

impl SpeculativeKind {
    /// Read the draft GGUF header metadata to determine the matching speculative method.
    #[must_use]
    pub fn infer_from_gguf(draft_path: &Path) -> Self {
        let Some(raw) = draft_path.to_str() else {
            return Self::Simple;
        };
        let Ok(c_path) = CString::new(raw) else {
            return Self::Simple;
        };
        let code = unsafe { llama_cpp_sys_2::llama_rs_speculative_kind_from_gguf(c_path.as_ptr()) };
        match code {
            1 => Self::Mtp,
            2 => Self::DFlash,
            3 => Self::DFlash2,
            4 => Self::DSpark,
            5 => Self::LiliCorr,
            6 => Self::Eagle3,
            _ => Self::Simple,
        }
    }

    /// True when target and draft models share a compatible vocabulary.
    #[must_use]
    pub fn is_compatible(target: &LlamaModel, draft: &LlamaModel) -> bool {
        unsafe {
            llama_cpp_sys_2::llama_rs_speculative_are_compatible(
                target.model.as_ptr(),
                draft.model.as_ptr(),
            )
        }
    }

    /// True when the draft context must be created with `LlamaContextType::Mtp`.
    #[must_use]
    pub const fn needs_mtp_context(self) -> bool {
        matches!(self, Self::Mtp)
    }

    /// True for parallel block-diffusion drafters (`DFlash` family) that decode a full block
    /// of tokens in a single forward pass and sample every block position on the backend.
    #[must_use]
    pub const fn is_block_drafter(self) -> bool {
        matches!(
            self,
            Self::DFlash | Self::DFlash2 | Self::DSpark | Self::LiliCorr
        )
    }

    /// Short human-readable label for logs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Simple => "draft-simple",
            Self::Mtp => "draft-mtp",
            Self::DFlash => "draft-dflash",
            Self::DFlash2 => "draft-dflash2",
            Self::DSpark => "draft-dspark",
            Self::LiliCorr => "draft-lilicorr",
            Self::Eagle3 => "draft-eagle3",
        }
    }
}

/// Parameters for same-model MTP speculative decoding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MtpSpeculativeParams {
    /// Maximum number of draft tokens to propose.
    pub n_max: i32,
    /// Minimum number of draft tokens required before returning a draft.
    pub n_min: i32,
    /// Minimum draft probability accepted by llama.cpp's MTP drafter.
    pub p_min: f32,
}

impl Default for MtpSpeculativeParams {
    fn default() -> Self {
        Self {
            n_max: 3,
            n_min: 0,
            p_min: 0.0,
        }
    }
}

/// Errors returned by the MTP speculative wrapper.
#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum MtpSpeculativeError {
    /// Invalid parameters were provided.
    #[error("invalid MTP speculative parameters")]
    InvalidParams,
    /// llama.cpp returned a null speculative handle.
    #[error("llama.cpp failed to initialize MTP speculative decoding")]
    InitFailed,
    /// llama.cpp rejected a wrapper call.
    #[error("llama.cpp MTP speculative call failed with status {0}")]
    Status(i32),
    /// The draft output exceeded the caller-provided bound.
    #[error("llama.cpp MTP draft exceeded configured maximum")]
    DraftOverflow,
}

/// RAII owner for a same-model MTP speculative context.
///
/// This wrapper currently binds llama.cpp's speculative state to sequence 0.
/// Batches passed to [`Self::process`] must therefore contain only sequence 0.
#[derive(Debug)]
pub struct MtpSpeculative<'model> {
    raw: Ptr<llama_cpp_sys_2::llama_rs_mtp_speculative>,
    // Drop `draft_context` BEFORE `target_context`: shared-KV drafters (e.g. Gemma 4)
    // hold `ctx_other = target_context` and must be freed while `target_context` is still alive.
    draft_context: LlamaContext<'model>,
    target_context: LlamaContext<'model>,
    kind: SpeculativeKind,
    n_max: usize,
}

// SAFETY: Similar to `LlamaContext`; not bound to any particular thread, but
// also cannot be used from multiple threads at a time.
unsafe impl Send for MtpSpeculative<'_> {}

impl<'model> MtpSpeculative<'model> {
    /// Create a new MTP speculative helper from a target context and an MTP
    /// draft context.
    ///
    /// # Errors
    ///
    /// Returns an error if parameters are invalid or llama.cpp cannot
    /// initialize the speculative implementation for the loaded model.
    pub fn new(
        target_context: LlamaContext<'model>,
        draft_context: LlamaContext<'model>,
        params: MtpSpeculativeParams,
    ) -> Result<Self, MtpSpeculativeError> {
        Self::new_with_kind(target_context, draft_context, SpeculativeKind::Mtp, params)
    }

    /// Create a universal speculative helper (`Mtp`, `DFlash`, `DFlash2`, `Eagle3`, `Simple`, etc.)
    /// from a target context and a draft context.
    ///
    /// # Errors
    ///
    /// Returns an error if parameters are invalid, vocabularies are incompatible, or llama.cpp
    /// cannot initialize the requested speculative implementation.
    pub fn new_with_kind(
        mut target_context: LlamaContext<'model>,
        mut draft_context: LlamaContext<'model>,
        kind: SpeculativeKind,
        params: MtpSpeculativeParams,
    ) -> Result<Self, MtpSpeculativeError> {
        if params.n_max <= 0 || params.n_min < 0 || params.n_min > params.n_max {
            return Err(MtpSpeculativeError::InvalidParams);
        }
        let n_max =
            usize::try_from(params.n_max).map_err(|_| MtpSpeculativeError::InvalidParams)?;

        let raw = unsafe {
            llama_cpp_sys_2::llama_rs_speculative_init_ex(
                target_context.context.as_mut_ptr(),
                draft_context.context.as_mut_ptr(),
                kind as i32,
                params.n_max,
                params.n_min,
                params.p_min,
            )
        };
        let raw = Ptr::new(raw).ok_or(MtpSpeculativeError::InitFailed)?;

        Ok(Self {
            raw,
            target_context,
            draft_context,
            kind,
            n_max,
        })
    }

    /// The speculative decoding method active on this wrapper.
    #[must_use]
    pub const fn kind(&self) -> SpeculativeKind {
        self.kind
    }

    /// Access the target context.
    #[must_use]
    pub fn target_context(&self) -> &LlamaContext<'model> {
        &self.target_context
    }

    /// Access the target context for decode and cache rollback operations.
    pub fn target_context_mut(&mut self) -> &mut LlamaContext<'model> {
        &mut self.target_context
    }

    /// Access the draft context for cache rollback operations.
    pub fn draft_context_mut(&mut self) -> &mut LlamaContext<'model> {
        &mut self.draft_context
    }

    /// Begin a new generation from the given prompt tokens.
    ///
    /// # Errors
    ///
    /// Returns an error if llama.cpp rejects the call.
    pub fn begin(&mut self, prompt_tokens: &[LlamaToken]) -> Result<(), MtpSpeculativeError> {
        let prompt = tokens_to_raw(prompt_tokens);
        let status = unsafe {
            llama_cpp_sys_2::llama_rs_mtp_speculative_begin(
                self.raw.as_mut_ptr(),
                prompt.as_ptr(),
                prompt.len(),
            )
        };
        status_to_result(status)
    }

    /// Process a batch that was just decoded by the target context.
    ///
    /// The batch must contain token input for sequence 0 only.
    ///
    /// # Errors
    ///
    /// Returns an error if llama.cpp cannot update the MTP draft context.
    pub fn process(&mut self, batch: &LlamaBatch<'_>) -> Result<(), MtpSpeculativeError> {
        let status = unsafe {
            llama_cpp_sys_2::llama_rs_mtp_speculative_process(
                self.raw.as_mut_ptr(),
                std::ptr::from_ref(&batch.llama_batch),
            )
        };
        status_to_result(status)
    }

    /// Generate up to `at_most` draft tokens after `id_last` (and never more than
    /// the `n_max` this was made with).
    ///
    /// # Errors
    ///
    /// Returns an error if llama.cpp rejects the draft operation or emits more
    /// draft tokens than requested.
    pub fn draft(
        &mut self,
        n_past: i32,
        id_last: LlamaToken,
        prompt_tokens: &[LlamaToken],
        at_most: usize,
    ) -> Result<Vec<LlamaToken>, MtpSpeculativeError> {
        if n_past < 0 {
            return Err(MtpSpeculativeError::InvalidParams);
        }
        if at_most == 0 {
            return Ok(Vec::new());
        }

        let prompt = tokens_to_raw(prompt_tokens);
        let mut raw_out = vec![0; self.n_max.min(at_most)];
        let mut out_len = 0_usize;
        let status = unsafe {
            llama_cpp_sys_2::llama_rs_mtp_speculative_draft(
                self.raw.as_mut_ptr(),
                n_past,
                id_last.0,
                prompt.as_ptr(),
                prompt.len(),
                raw_out.as_mut_ptr(),
                raw_out.len(),
                &raw mut out_len,
            )
        };
        if status == llama_cpp_sys_2::LLAMA_RS_STATUS_ALLOCATION_FAILED {
            return Err(MtpSpeculativeError::DraftOverflow);
        }
        status_to_result(status)?;
        raw_out.truncate(out_len);
        Ok(raw_out.into_iter().map(LlamaToken).collect())
    }

    /// Notify llama.cpp how many draft tokens the target context accepted.
    ///
    /// # Errors
    ///
    /// Returns an error if llama.cpp rejects the call.
    pub fn accept(&mut self, n_accepted: u16) -> Result<(), MtpSpeculativeError> {
        let status = unsafe {
            llama_cpp_sys_2::llama_rs_mtp_speculative_accept(self.raw.as_mut_ptr(), n_accepted)
        };
        status_to_result(status)
    }
}

impl MtpSpeculative<'_> {
    /// The most draft tokens one call to [`Self::draft`] can return.
    #[must_use]
    pub fn n_max(&self) -> usize {
        self.n_max
    }
}

impl Drop for MtpSpeculative<'_> {
    fn drop(&mut self) {
        unsafe { llama_cpp_sys_2::llama_rs_mtp_speculative_free(self.raw.as_mut_ptr()) }
    }
}

fn tokens_to_raw(tokens: &[LlamaToken]) -> Vec<llama_cpp_sys_2::llama_token> {
    tokens.iter().map(|token| token.0).collect()
}

fn status_to_result(status: llama_cpp_sys_2::llama_rs_status) -> Result<(), MtpSpeculativeError> {
    if status_is_ok(status) {
        Ok(())
    } else {
        Err(MtpSpeculativeError::Status(status as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static_assertions::assert_impl_all!(MtpSpeculative<'static>: Send);
    // This would be unsound, see `impl Send for MtpSpeculative`.
    static_assertions::assert_not_impl_any!(MtpSpeculative<'static>: Sync);
}
