//! Compares the bindings in this crate with the llama.cpp they are linked to.
//!
//! The bindings are generated ahead of time, so an update of the vendored
//! llama.cpp can move a field without any compile error; every setting after it
//! would then be read from the wrong place.

use crate::*;
use std::ffi::CStr;
use std::mem::{offset_of, size_of};
use std::os::raw::c_char;

#[repr(C)]
struct LayoutEntry {
    name: *const c_char,
    value: usize,
}

extern "C" {
    fn llama_rs_layout(count: *mut usize) -> *const LayoutEntry;
}

macro_rules! layout {
    ($out:expr, $($ty:ident { $($field:ident),* }),+ $(,)?) => {$(
        $out.push((stringify!($ty), size_of::<$ty>()));
        $($out.push((concat!(stringify!($ty), ".", stringify!($field)), offset_of!($ty, $field)));)*
    )+};
}

fn bindings() -> Vec<(&'static str, usize)> {
    let mut out = vec![
        ("GGML_TYPE_COUNT", GGML_TYPE_COUNT as usize),
        ("GGML_OP_COUNT", GGML_OP_COUNT as usize),
    ];
    layout!(
        out,
        llama_model_params { devices, tensor_buft_overrides, n_gpu_layers, split_mode, load_mode, lazy_mode, main_gpu, tensor_split, progress_callback, progress_callback_user_data, kv_overrides, vocab_only, check_tensors, use_extra_bufts, no_host, no_alloc, load_mtp },
        llama_context_params { n_ctx, n_batch, n_ubatch, n_seq_max, n_rs_seq, n_outputs_max, n_outputs_max_per_seq, n_threads, n_threads_batch, ctx_type, rope_scaling_type, pooling_type, attention_type, flash_attn_type, rope_freq_base, rope_freq_scale, yarn_ext_factor, yarn_attn_factor, yarn_beta_fast, yarn_beta_slow, yarn_orig_ctx, cb_eval, cb_eval_user_data, type_k, type_v, moe_cache_size, moe_cache_cpu_share, kv_offload_dir, abort_callback, abort_callback_data, embeddings, offload_kqv, no_perf, op_offload, swa_full, kv_unified, samplers, n_samplers, ctx_other },
        llama_batch { n_tokens, token, embd, pos, n_seq_id, seq_id, logits },
        llama_model_quantize_params {},
        llama_token_data_array {},
        llama_sampler_chain_params {}
    );
    #[cfg(feature = "mtmd")]
    layout!(
        out,
        mtmd_context_params { use_gpu, device, print_timings, n_threads, image_marker, media_marker, flash_attn_type, warmup, image_min_tokens, image_max_tokens, cb_eval, cb_eval_user_data, batch_max_tokens, progress_callback, progress_callback_user_data },
        mtmd_helper_video_init_params { fps_target, ffmpeg_bin_dir, timestamp_interval_ms, no_soundtrack, decoder, no_pixel_aspect },
        mtmd_helper_init_opt {},
        mtmd_helper_video_stream_info {},
        mtmd_gen_audio_info {}
    );
    out
}

/// Everything the bindings and the linked llama.cpp disagree on; empty when they match.
pub fn layout_mismatches() -> Vec<String> {
    let mut count = 0;
    // SAFETY: returns a static table of `count` entries with static names.
    let linked = unsafe {
        let entries = llama_rs_layout(&mut count);
        std::slice::from_raw_parts(entries, count)
    };
    bindings()
        .into_iter()
        .filter_map(|(name, ours)| {
            let theirs = linked
                .iter()
                .find(|e| unsafe { CStr::from_ptr(e.name) }.to_bytes() == name.as_bytes())
                .map(|e| e.value);
            (theirs != Some(ours)).then(|| format!("{name}: bindings {ours}, llama.cpp {theirs:?}"))
        })
        .collect()
}
