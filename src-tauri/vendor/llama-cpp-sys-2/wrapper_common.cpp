#include "wrapper_common.h"

#include <algorithm>
#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <memory>
#include <string>
#include <stdint.h>
#include <vector>

#include "llama.cpp/common/chat.h"
#include "llama.cpp/common/common.h"
#include "llama.cpp/common/fit.h"
#include "llama.cpp/common/json.h"
#include "llama.cpp/common/json-schema-to-grammar.h"
#include "llama.cpp/common/sampling.h"
#include "llama.cpp/common/speculative.h"
#include "llama.cpp/include/llama.h"
#include "llama.cpp/src/llama-ext.h"
#include "llama.cpp/tools/mtmd/mtmd.h"
#include "llama.cpp/tools/mtmd/mtmd-helper.h"
#include "wrapper_utils.h"

// Sizes and field offsets as this llama.cpp has them, to compare with the Rust bindings (layout.rs).
#define LAYOUT_SIZE(s) { #s, sizeof(struct s) }
#define LAYOUT_FIELD(s, f) { #s "." #f, offsetof(struct s, f) }
#define LAYOUT_VALUE(v) { #v, (size_t) v }

extern "C" const struct llama_rs_layout_entry * llama_rs_layout(size_t * count) {
    static const llama_rs_layout_entry entries[] = {
        LAYOUT_SIZE(llama_model_params),
        LAYOUT_FIELD(llama_model_params, devices),
        LAYOUT_FIELD(llama_model_params, tensor_buft_overrides),
        LAYOUT_FIELD(llama_model_params, n_gpu_layers),
        LAYOUT_FIELD(llama_model_params, split_mode),
        LAYOUT_FIELD(llama_model_params, load_mode),
        LAYOUT_FIELD(llama_model_params, lazy_mode),
        LAYOUT_FIELD(llama_model_params, main_gpu),
        LAYOUT_FIELD(llama_model_params, tensor_split),
        LAYOUT_FIELD(llama_model_params, progress_callback),
        LAYOUT_FIELD(llama_model_params, progress_callback_user_data),
        LAYOUT_FIELD(llama_model_params, kv_overrides),
        LAYOUT_FIELD(llama_model_params, vocab_only),
        LAYOUT_FIELD(llama_model_params, check_tensors),
        LAYOUT_FIELD(llama_model_params, use_extra_bufts),
        LAYOUT_FIELD(llama_model_params, no_host),
        LAYOUT_FIELD(llama_model_params, no_alloc),
        LAYOUT_FIELD(llama_model_params, load_mtp),
        LAYOUT_SIZE(llama_context_params),
        LAYOUT_FIELD(llama_context_params, n_ctx),
        LAYOUT_FIELD(llama_context_params, n_batch),
        LAYOUT_FIELD(llama_context_params, n_ubatch),
        LAYOUT_FIELD(llama_context_params, n_seq_max),
        LAYOUT_FIELD(llama_context_params, n_rs_seq),
        LAYOUT_FIELD(llama_context_params, n_outputs_max),
        LAYOUT_FIELD(llama_context_params, n_outputs_max_per_seq),
        LAYOUT_FIELD(llama_context_params, n_threads),
        LAYOUT_FIELD(llama_context_params, n_threads_batch),
        LAYOUT_FIELD(llama_context_params, ctx_type),
        LAYOUT_FIELD(llama_context_params, rope_scaling_type),
        LAYOUT_FIELD(llama_context_params, pooling_type),
        LAYOUT_FIELD(llama_context_params, attention_type),
        LAYOUT_FIELD(llama_context_params, flash_attn_type),
        LAYOUT_FIELD(llama_context_params, rope_freq_base),
        LAYOUT_FIELD(llama_context_params, rope_freq_scale),
        LAYOUT_FIELD(llama_context_params, yarn_ext_factor),
        LAYOUT_FIELD(llama_context_params, yarn_attn_factor),
        LAYOUT_FIELD(llama_context_params, yarn_beta_fast),
        LAYOUT_FIELD(llama_context_params, yarn_beta_slow),
        LAYOUT_FIELD(llama_context_params, yarn_orig_ctx),
        LAYOUT_FIELD(llama_context_params, cb_eval),
        LAYOUT_FIELD(llama_context_params, cb_eval_user_data),
        LAYOUT_FIELD(llama_context_params, type_k),
        LAYOUT_FIELD(llama_context_params, type_v),
        LAYOUT_FIELD(llama_context_params, moe_cache_size),
        LAYOUT_FIELD(llama_context_params, moe_cache_cpu_share),
        LAYOUT_FIELD(llama_context_params, kv_offload_dir),
        LAYOUT_FIELD(llama_context_params, abort_callback),
        LAYOUT_FIELD(llama_context_params, abort_callback_data),
        LAYOUT_FIELD(llama_context_params, embeddings),
        LAYOUT_FIELD(llama_context_params, offload_kqv),
        LAYOUT_FIELD(llama_context_params, no_perf),
        LAYOUT_FIELD(llama_context_params, op_offload),
        LAYOUT_FIELD(llama_context_params, swa_full),
        LAYOUT_FIELD(llama_context_params, kv_unified),
        LAYOUT_FIELD(llama_context_params, samplers),
        LAYOUT_FIELD(llama_context_params, n_samplers),
        LAYOUT_FIELD(llama_context_params, ctx_other),
        LAYOUT_SIZE(llama_batch),
        LAYOUT_FIELD(llama_batch, n_tokens),
        LAYOUT_FIELD(llama_batch, token),
        LAYOUT_FIELD(llama_batch, embd),
        LAYOUT_FIELD(llama_batch, pos),
        LAYOUT_FIELD(llama_batch, n_seq_id),
        LAYOUT_FIELD(llama_batch, seq_id),
        LAYOUT_FIELD(llama_batch, logits),
        LAYOUT_SIZE(mtmd_context_params),
        LAYOUT_FIELD(mtmd_context_params, use_gpu),
        LAYOUT_FIELD(mtmd_context_params, device),
        LAYOUT_FIELD(mtmd_context_params, print_timings),
        LAYOUT_FIELD(mtmd_context_params, n_threads),
        LAYOUT_FIELD(mtmd_context_params, image_marker),
        LAYOUT_FIELD(mtmd_context_params, media_marker),
        LAYOUT_FIELD(mtmd_context_params, flash_attn_type),
        LAYOUT_FIELD(mtmd_context_params, warmup),
        LAYOUT_FIELD(mtmd_context_params, image_min_tokens),
        LAYOUT_FIELD(mtmd_context_params, image_max_tokens),
        LAYOUT_FIELD(mtmd_context_params, cb_eval),
        LAYOUT_FIELD(mtmd_context_params, cb_eval_user_data),
        LAYOUT_FIELD(mtmd_context_params, batch_max_tokens),
        LAYOUT_FIELD(mtmd_context_params, progress_callback),
        LAYOUT_FIELD(mtmd_context_params, progress_callback_user_data),
        LAYOUT_SIZE(mtmd_helper_video_init_params),
        LAYOUT_FIELD(mtmd_helper_video_init_params, fps_target),
        LAYOUT_FIELD(mtmd_helper_video_init_params, ffmpeg_bin_dir),
        LAYOUT_FIELD(mtmd_helper_video_init_params, timestamp_interval_ms),
        LAYOUT_FIELD(mtmd_helper_video_init_params, no_soundtrack),
        LAYOUT_FIELD(mtmd_helper_video_init_params, decoder),
        LAYOUT_FIELD(mtmd_helper_video_init_params, no_pixel_aspect),
        LAYOUT_SIZE(llama_model_quantize_params),
        LAYOUT_SIZE(llama_token_data_array),
        LAYOUT_SIZE(llama_sampler_chain_params),
        LAYOUT_SIZE(mtmd_helper_init_opt),
        LAYOUT_SIZE(mtmd_helper_video_stream_info),
        LAYOUT_SIZE(mtmd_gen_audio_info),
        LAYOUT_VALUE(GGML_TYPE_COUNT),
        LAYOUT_VALUE(GGML_OP_COUNT),
    };
    *count = sizeof(entries) / sizeof(entries[0]);
    return entries;
}

extern "C" llama_rs_status llama_rs_json_schema_to_grammar(
    const char * schema_json,
    bool force_gbnf,
    char ** out_grammar) {
    if (!schema_json || !out_grammar) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }

    *out_grammar = nullptr;
    try {
        const auto schema = common_json::parse(schema_json);
        const auto grammar = json_schema_to_grammar(schema, force_gbnf);
        *out_grammar = llama_rs_dup_string(grammar);
        return *out_grammar ? LLAMA_RS_STATUS_OK : LLAMA_RS_STATUS_ALLOCATION_FAILED;
    } catch (const std::exception &) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

extern "C" void llama_rs_string_free(char * ptr) {
    if (ptr) {
        std::free(ptr);
    }
}

extern "C" struct llama_sampler * llama_rs_sampler_init_grammar(
    const struct llama_vocab * vocab,
    const char * grammar_str,
    const char * grammar_root) {
    try {
        return llama_sampler_init_grammar(vocab, grammar_str, grammar_root);
    } catch (...) {
        return nullptr;
    }
}

extern "C" struct llama_sampler * llama_rs_sampler_init_grammar_lazy(
    const struct llama_vocab * vocab,
    const char * grammar_str,
    const char * grammar_root,
    const char ** trigger_words,
    size_t num_trigger_words,
    const llama_token * trigger_tokens,
    size_t num_trigger_tokens) {
    try {
        std::vector<std::string> trigger_patterns;
        trigger_patterns.reserve(num_trigger_words);
        for (size_t i = 0; i < num_trigger_words; ++i) {
            const char * word = trigger_words ? trigger_words[i] : nullptr;
            if (word && word[0] != '\0') {
                trigger_patterns.push_back(regex_escape(word));
            }
        }
        std::vector<const char *> trigger_patterns_c;
        trigger_patterns_c.reserve(trigger_patterns.size());
        for (const auto & pattern : trigger_patterns) {
            trigger_patterns_c.push_back(pattern.c_str());
        }
        return llama_sampler_init_grammar_lazy_patterns(
            vocab,
            grammar_str,
            grammar_root,
            trigger_patterns_c.data(),
            trigger_patterns_c.size(),
            trigger_tokens,
            num_trigger_tokens);
    } catch (...) {
        return nullptr;
    }
}

extern "C" struct llama_sampler * llama_rs_sampler_init_grammar_lazy_patterns(
    const struct llama_vocab * vocab,
    const char * grammar_str,
    const char * grammar_root,
    const char ** trigger_patterns,
    size_t num_trigger_patterns,
    const llama_token * trigger_tokens,
    size_t num_trigger_tokens) {
    try {
        return llama_sampler_init_grammar_lazy_patterns(
            vocab,
            grammar_str,
            grammar_root,
            trigger_patterns,
            num_trigger_patterns,
            trigger_tokens,
            num_trigger_tokens);
    } catch (...) {
        return nullptr;
    }
}

extern "C" llama_rs_status llama_rs_sampler_accept(struct llama_sampler * sampler, llama_token token) {
    if (!sampler) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }
    try {
        llama_sampler_accept(sampler, token);
        return LLAMA_RS_STATUS_OK;
    } catch (const std::exception &) {
        return LLAMA_RS_STATUS_EXCEPTION;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

// Adapt the single model path to the path list required by llama.cpp v1.0.0's
// common_fit_params (a C++ symbol in libcommon).
// Returns common_params_fit_status as an int: 0 = success, 1 = failure, 2 = error.
extern "C" int llama_rs_fit_params(
    const char * path_model,
    struct llama_model_params * mparams,
    struct llama_context_params * cparams,
    float * tensor_split,
    struct llama_model_tensor_buft_override * tensor_buft_overrides,
    size_t * margins,
    uint32_t n_ctx_min,
    const void * extra,
    enum ggml_log_level log_level) {
    return static_cast<int>(common_fit_params(
        std::vector<std::string>{path_model},
        mparams,
        cparams,
        tensor_split,
        tensor_buft_overrides,
        margins,
        n_ctx_min,
        static_cast<const common_fit_extra_model *>(extra),
        log_level));
}

extern "C" void llama_rs_memory_breakdown_print(const struct llama_context * ctx) {
    common_memory_breakdown_print(ctx);
}

extern "C" size_t llama_rs_context_bytes(const struct llama_context * ctx) {
    size_t bytes = 0;
    for (const auto & entry : llama_get_memory_breakdown(ctx)) {
        bytes += entry.second.context + entry.second.compute;
    }
    return bytes;
}

struct llama_rs_mtp_speculative {
    common_params_speculative params;
    common_speculative * spec = nullptr;
    common_batch batch;
    std::vector<llama_token> prompt;
    std::vector<llama_token> draft;
    size_t last_draft_len = 0;
    bool draft_pending = false;
};

static constexpr llama_seq_id LLAMA_RS_MTP_SEQ_ID = 0;

static bool llama_rs_mtp_batch_compatible(const struct llama_batch & batch) {
    if (batch.n_tokens <= 0 || !batch.token || batch.embd || !batch.pos || !batch.n_seq_id ||
        !batch.seq_id) {
        return false;
    }
    for (int32_t k = 0; k < batch.n_tokens; ++k) {
        if (batch.n_seq_id[k] != 1 || !batch.seq_id[k] ||
            batch.seq_id[k][0] != LLAMA_RS_MTP_SEQ_ID) {
            return false;
        }
    }
    return true;
}

static void llama_rs_assign_tokens(
    std::vector<llama_token> & dst,
    const llama_token * tokens,
    size_t count) {
    if (count == 0) {
        dst.clear();
        return;
    }
    dst.assign(tokens, tokens + count);
}

static enum common_speculative_type llama_rs_spec_kind_to_type(int32_t spec_kind) {
    switch (spec_kind) {
        case 1: return COMMON_SPECULATIVE_TYPE_DRAFT_MTP;
        case 2: return COMMON_SPECULATIVE_TYPE_DRAFT_DFLASH;
        case 3: return COMMON_SPECULATIVE_TYPE_DRAFT_DFLASH2;
        case 4: return COMMON_SPECULATIVE_TYPE_DRAFT_DSPARK;
        case 5: return COMMON_SPECULATIVE_TYPE_DRAFT_LILICORR;
        case 6: return COMMON_SPECULATIVE_TYPE_DRAFT_EAGLE3;
        default: return COMMON_SPECULATIVE_TYPE_DRAFT_SIMPLE;
    }
}

static int32_t llama_rs_spec_type_to_kind(enum common_speculative_type t) {
    switch (t) {
        case COMMON_SPECULATIVE_TYPE_DRAFT_MTP:      return 1;
        case COMMON_SPECULATIVE_TYPE_DRAFT_DFLASH:   return 2;
        case COMMON_SPECULATIVE_TYPE_DRAFT_DFLASH2:  return 3;
        case COMMON_SPECULATIVE_TYPE_DRAFT_DSPARK:   return 4;
        case COMMON_SPECULATIVE_TYPE_DRAFT_LILICORR: return 5;
        case COMMON_SPECULATIVE_TYPE_DRAFT_EAGLE3:   return 6;
        default:                                     return 0;
    }
}

extern "C" int32_t llama_rs_speculative_kind_from_gguf(const char * draft_path) {
    if (!draft_path || !*draft_path) {
        return 0;
    }
    try {
        const auto types = common_speculative_types_from_gguf(draft_path);
        for (const auto t : types) {
            const int32_t kind = llama_rs_spec_type_to_kind(t);
            if (kind != 0) {
                return kind;
            }
        }
        return 0;
    } catch (...) {
        return 0;
    }
}

extern "C" bool llama_rs_speculative_are_compatible(
    const struct llama_model * model_tgt,
    const struct llama_model * model_dft) {
    if (!model_tgt || !model_dft) {
        return false;
    }
    try {
        return common_speculative_are_compatible(model_tgt, model_dft);
    } catch (...) {
        return false;
    }
}

extern "C" struct llama_rs_mtp_speculative * llama_rs_speculative_init_ex(
    struct llama_context * ctx_tgt,
    struct llama_context * ctx_dft,
    int32_t spec_kind,
    int32_t n_max,
    int32_t n_min,
    float p_min) {
    if (!ctx_tgt || !ctx_dft || n_max <= 0 || n_min < 0 || n_min > n_max) {
        return nullptr;
    }

    try {
        const struct llama_model * model_tgt = llama_get_model(ctx_tgt);
        const struct llama_model * model_dft = llama_get_model(ctx_dft);
        if (!model_tgt || !model_dft || !common_speculative_are_compatible(model_tgt, model_dft)) {
            return nullptr;
        }

        auto wrapper = std::make_unique<llama_rs_mtp_speculative>();
        wrapper->params.types = { llama_rs_spec_kind_to_type(spec_kind) };
        wrapper->params.draft.ctx_tgt = ctx_tgt;
        wrapper->params.draft.ctx_dft = ctx_dft;
        wrapper->params.draft.n_max = n_max;
        wrapper->params.draft.n_min = n_min;
        wrapper->params.draft.p_min = p_min;
        wrapper->batch = common_batch(ctx_tgt);

        wrapper->spec = common_speculative_init(wrapper->params, 1);
        if (!wrapper->spec) {
            return nullptr;
        }

        return wrapper.release();
    } catch (...) {
        return nullptr;
    }
}

extern "C" struct llama_rs_mtp_speculative * llama_rs_mtp_speculative_init(
    struct llama_context * ctx_tgt,
    struct llama_context * ctx_dft,
    int32_t n_max,
    int32_t n_min,
    float p_min) {
    return llama_rs_speculative_init_ex(ctx_tgt, ctx_dft, 1, n_max, n_min, p_min);
}

extern "C" void llama_rs_mtp_speculative_free(struct llama_rs_mtp_speculative * spec) {
    if (!spec) {
        return;
    }
    if (spec->spec) {
        common_speculative_free(spec->spec);
        spec->spec = nullptr;
    }
    delete spec;
}

extern "C" llama_rs_status llama_rs_mtp_speculative_begin(
    struct llama_rs_mtp_speculative * spec,
    const llama_token * prompt_tokens,
    size_t prompt_tokens_count) {
    if (!spec || !spec->spec || (!prompt_tokens && prompt_tokens_count > 0)) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }

    try {
        llama_rs_assign_tokens(spec->prompt, prompt_tokens, prompt_tokens_count);
        spec->last_draft_len = 0;
        spec->draft_pending = false;
        common_speculative_begin(spec->spec, LLAMA_RS_MTP_SEQ_ID, spec->prompt);
        return LLAMA_RS_STATUS_OK;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

extern "C" llama_rs_status llama_rs_mtp_speculative_process(
    struct llama_rs_mtp_speculative * spec,
    const struct llama_batch * batch) {
    if (!spec || !spec->spec || !batch) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }
    if (!llama_rs_mtp_batch_compatible(*batch)) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }

    try {
        spec->batch.clear();
        for (int32_t k = 0; k < batch->n_tokens; ++k) {
            const bool output = batch->logits ? batch->logits[k] != 0 : k == batch->n_tokens - 1;
            spec->batch.add(batch->token[k], batch->pos[k], LLAMA_RS_MTP_SEQ_ID, output);
        }
        return common_speculative_process(spec->spec, spec->batch)
            ? LLAMA_RS_STATUS_OK
            : LLAMA_RS_STATUS_EXCEPTION;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

extern "C" llama_rs_status llama_rs_mtp_speculative_draft(
    struct llama_rs_mtp_speculative * spec,
    llama_pos n_past,
    llama_token id_last,
    const llama_token * prompt_tokens,
    size_t prompt_tokens_count,
    llama_token * out_tokens,
    size_t out_tokens_capacity,
    size_t * out_tokens_count) {
    if (!spec || !spec->spec || (!prompt_tokens && prompt_tokens_count > 0) ||
        !out_tokens_count || n_past < 0) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }

    try {
        if (spec->draft_pending) {
            return LLAMA_RS_STATUS_INVALID_ARGUMENT;
        }
        llama_rs_assign_tokens(spec->prompt, prompt_tokens, prompt_tokens_count);
        spec->draft.clear();
        spec->last_draft_len = 0;

        auto & params = common_speculative_get_draft_params(spec->spec, LLAMA_RS_MTP_SEQ_ID);
        params = {
            true,
            // the caller's room is this step's limit: a shallower step costs less
            (int32_t) std::min<size_t>(spec->params.draft.n_max, out_tokens_capacity),
            n_past,
            id_last,
            &spec->prompt,
            &spec->draft,
        };

        common_speculative_draft(spec->spec);

        *out_tokens_count = spec->draft.size();
        if (spec->draft.size() > out_tokens_capacity) {
            return LLAMA_RS_STATUS_ALLOCATION_FAILED;
        }
        if (!spec->draft.empty() && !out_tokens) {
            return LLAMA_RS_STATUS_INVALID_ARGUMENT;
        }
        if (!spec->draft.empty()) {
            std::memcpy(out_tokens, spec->draft.data(), spec->draft.size() * sizeof(llama_token));
        }
        spec->last_draft_len = spec->draft.size();
        spec->draft_pending = !spec->draft.empty();
        return LLAMA_RS_STATUS_OK;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

extern "C" llama_rs_status llama_rs_mtp_speculative_accept(
    struct llama_rs_mtp_speculative * spec,
    uint16_t n_accepted) {
    if (!spec || !spec->spec) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }
    if (!spec->draft_pending || n_accepted > spec->last_draft_len) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }

    try {
        common_speculative_accept(spec->spec, LLAMA_RS_MTP_SEQ_ID, n_accepted);
        spec->last_draft_len = 0;
        spec->draft_pending = false;
        return LLAMA_RS_STATUS_OK;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}


// ---- OpenAI-style chat on the model's own template (see wrapper_common.h) ----

struct llama_rs_chat_templates {
    common_chat_templates_ptr tmpls;
};

struct llama_rs_chat_oai {
    common_chat_parser_params parser_params;
    const llama_vocab * vocab = nullptr;
};

extern "C" llama_rs_status llama_rs_chat_templates_init(
    const struct llama_model * model,
    struct llama_rs_chat_templates ** out_templates,
    char ** out_error) {
    if (out_error) {
        *out_error = nullptr;
    }
    if (!model || !out_templates) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }
    *out_templates = nullptr;
    try {
        auto templates = std::make_unique<llama_rs_chat_templates>();
        templates->tmpls = common_chat_templates_init(model, "");
        if (!templates->tmpls) {
            return LLAMA_RS_STATUS_EXCEPTION;
        }
        *out_templates = templates.release();
        return LLAMA_RS_STATUS_OK;
    } catch (const std::exception & e) {
        if (out_error) {
            *out_error = llama_rs_dup_string(e.what());
        }
        return LLAMA_RS_STATUS_EXCEPTION;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

extern "C" void llama_rs_chat_templates_free(struct llama_rs_chat_templates * templates) {
    delete templates;
}

extern "C" llama_rs_status llama_rs_chat_oai_init(
    const struct llama_rs_chat_templates * templates,
    const struct llama_model * model,
    const char * request_json,
    struct llama_rs_chat_oai ** out_chat,
    char ** out_info_json) {
    if (!templates || !model || !request_json || !out_chat || !out_info_json) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }
    *out_chat = nullptr;
    *out_info_json = nullptr;
    try {
        const auto request = common_json::parse(request_json);
        common_chat_templates_inputs inputs;
        inputs.messages = common_chat_msgs_parse_oaicompat(request.at("messages"));
        if (request.contains("tools") && request.at("tools").is_array()) {
            inputs.tools = common_chat_tools_parse_oaicompat(request.at("tools"));
        }
        if (request.contains("tool_choice") && !request.at("tool_choice").is_null()) {
            inputs.tool_choice = common_chat_tool_choice_parse_oaicompat(request.at("tool_choice"), inputs.tools);
        }
        if (request.contains("parallel_tool_calls") && request.at("parallel_tool_calls").is_boolean()) {
            inputs.parallel_tool_calls = request.at("parallel_tool_calls").get<bool>();
        }
        if (request.contains("enable_thinking") && request.at("enable_thinking").is_boolean()) {
            inputs.enable_thinking = request.at("enable_thinking").get<bool>();
        }
        inputs.reasoning_format      = COMMON_REASONING_FORMAT_AUTO;
        inputs.add_generation_prompt = true;
        inputs.use_jinja             = true;

        auto applied = common_chat_templates_apply(templates->tmpls.get(), inputs);
        const llama_vocab * vocab = llama_model_get_vocab(model);

        // The grammar's triggers, as llama.cpp's own sampler setup turns them into patterns and tokens.
        common_params_sampling resolved;
        resolved.grammar_lazy = applied.grammar_lazy;
        // A tool marker that is one token in this model (LFM2.5, MiniCPM5) is refused as a trigger unless preserved first.
        common_sampling_add_preserved_tokens(resolved, vocab, applied.preserved_tokens);
        common_sampling_add_grammar_triggers(resolved, vocab, applied.grammar_triggers);
        common_json patterns = common_json::array();
        common_json tokens   = common_json::array();
        for (const auto & trigger : resolved.grammar_triggers) {
            switch (trigger.type) {
                case COMMON_GRAMMAR_TRIGGER_TYPE_WORD:
                    patterns.push_back(regex_escape(trigger.value));
                    break;
                case COMMON_GRAMMAR_TRIGGER_TYPE_PATTERN:
                    patterns.push_back(trigger.value);
                    break;
                case COMMON_GRAMMAR_TRIGGER_TYPE_PATTERN_FULL: {
                    const auto & pattern = trigger.value;
                    std::string anchored = "^$";
                    if (!pattern.empty()) {
                        anchored = (pattern.front() != '^' ? "^" : "") + pattern + (pattern.back() != '$' ? "$" : "");
                    }
                    patterns.push_back(anchored);
                    break;
                }
                case COMMON_GRAMMAR_TRIGGER_TYPE_TOKEN:
                    tokens.push_back((int64_t) trigger.token);
                    break;
            }
        }
        common_json stops = common_json::array();
        for (const auto & stop : applied.additional_stops) {
            stops.push_back(stop);
        }

        auto chat = std::make_unique<llama_rs_chat_oai>();
        chat->vocab                           = vocab;
        chat->parser_params.format            = applied.format;
        chat->parser_params.generation_prompt = common_chat_input_tokenize(vocab, applied.generation_prompt);
        chat->parser_params.parser            = std::move(applied.parser);

        common_json info = common_json::object();
        info["prompt"]           = applied.prompt.str();
        info["generation_prompt"] = applied.generation_prompt;
        info["grammar"]          = applied.grammar;
        info["grammar_lazy"]     = applied.grammar_lazy;
        info["trigger_patterns"] = patterns;
        info["trigger_tokens"]   = tokens;
        info["stops"]            = stops;
        info["format"]           = std::string(common_chat_format_name(applied.format));
        *out_info_json = llama_rs_dup_string(info.dump_safe());
        *out_chat      = chat.release();
        return *out_info_json ? LLAMA_RS_STATUS_OK : LLAMA_RS_STATUS_ALLOCATION_FAILED;
    } catch (const std::exception & e) {
        *out_info_json = llama_rs_dup_string(e.what());
        return LLAMA_RS_STATUS_EXCEPTION;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

extern "C" llama_rs_status llama_rs_chat_oai_parse(
    const struct llama_rs_chat_oai * chat,
    const char * text,
    bool is_partial,
    char ** out_msg_json) {
    if (!chat || !text || !out_msg_json) {
        return LLAMA_RS_STATUS_INVALID_ARGUMENT;
    }
    *out_msg_json = nullptr;
    try {
        const auto input = common_chat_input_tokenize(chat->vocab, text);
        auto msg = common_chat_parse(input, is_partial, chat->parser_params);
        msg.role = "assistant";
        *out_msg_json = llama_rs_dup_string(msg.to_json_oaicompat(true).dump_safe());
        return *out_msg_json ? LLAMA_RS_STATUS_OK : LLAMA_RS_STATUS_ALLOCATION_FAILED;
    } catch (const std::exception & e) {
        *out_msg_json = llama_rs_dup_string(e.what());
        return LLAMA_RS_STATUS_EXCEPTION;
    } catch (...) {
        return LLAMA_RS_STATUS_EXCEPTION;
    }
}

extern "C" void llama_rs_chat_oai_free(struct llama_rs_chat_oai * chat) {
    delete chat;
}
