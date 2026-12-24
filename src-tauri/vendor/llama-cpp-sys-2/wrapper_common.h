#pragma once

#include "llama.cpp/include/llama.h"

#include <stdbool.h>
#include <stddef.h>

struct llama_model;
struct llama_sampler;
struct llama_rs_mtp_speculative;
struct llama_vocab;

#include "wrapper_utils.h"

#ifdef __cplusplus
extern "C" {
#endif

struct llama_rs_layout_entry {
    const char * name;
    size_t value;
};

const struct llama_rs_layout_entry * llama_rs_layout(size_t * count);

llama_rs_status llama_rs_json_schema_to_grammar(
    const char * schema_json,
    bool force_gbnf,
    char ** out_grammar);

struct llama_sampler * llama_rs_sampler_init_grammar(
    const struct llama_vocab * vocab,
    const char * grammar_str,
    const char * grammar_root);

struct llama_sampler * llama_rs_sampler_init_grammar_lazy(
    const struct llama_vocab * vocab,
    const char * grammar_str,
    const char * grammar_root,
    const char ** trigger_words,
    size_t num_trigger_words,
    const llama_token * trigger_tokens,
    size_t num_trigger_tokens);

struct llama_sampler * llama_rs_sampler_init_grammar_lazy_patterns(
    const struct llama_vocab * vocab,
    const char * grammar_str,
    const char * grammar_root,
    const char ** trigger_patterns,
    size_t num_trigger_patterns,
    const llama_token * trigger_tokens,
    size_t num_trigger_tokens);

llama_rs_status llama_rs_sampler_accept(struct llama_sampler * sampler, llama_token token);

// Fit model/context params to device memory (wraps llama.cpp's common_fit_params).
// Returns common_params_fit_status as an int: 0 = success, 1 = failure, 2 = error.
int llama_rs_fit_params(
    const char * path_model,
    struct llama_model_params * mparams,
    struct llama_context_params * cparams,
    float * tensor_split,
    struct llama_model_tensor_buft_override * tensor_buft_overrides,
    size_t * margins,
    uint32_t n_ctx_min,
    const void * extra,
    enum ggml_log_level log_level);

void llama_rs_memory_breakdown_print(const struct llama_context * ctx);

// Bytes this context holds on every device: caches, running states and work buffers,
// as llama.cpp allocated them. The model's weights are not in it.
size_t llama_rs_context_bytes(const struct llama_context * ctx);

struct llama_rs_mtp_speculative * llama_rs_mtp_speculative_init(
    struct llama_context * ctx_tgt,
    struct llama_context * ctx_dft,
    int32_t n_max,
    int32_t n_min,
    float p_min);

/* Universal speculative decoding init supporting all llama.cpp draft types:
 * spec_kind: 0 = draft-simple, 1 = draft-mtp, 2 = draft-dflash, 3 = draft-dflash2,
 *            4 = draft-dspark, 5 = draft-lilicorr, 6 = draft-eagle3.
 * Verifies vocab compatibility between target and draft models before init. */
struct llama_rs_mtp_speculative * llama_rs_speculative_init_ex(
    struct llama_context * ctx_tgt,
    struct llama_context * ctx_dft,
    int32_t spec_kind,
    int32_t n_max,
    int32_t n_min,
    float p_min);

/* Infer spec_kind (0..6 above) from a draft GGUF's metadata; returns 0 (draft-simple) if unknown. */
int32_t llama_rs_speculative_kind_from_gguf(const char * draft_path);

/* True when target and draft models have compatible vocabularies for speculative decoding. */
bool llama_rs_speculative_are_compatible(
    const struct llama_model * model_tgt,
    const struct llama_model * model_dft);

void llama_rs_mtp_speculative_free(struct llama_rs_mtp_speculative * spec);

llama_rs_status llama_rs_mtp_speculative_begin(
    struct llama_rs_mtp_speculative * spec,
    const llama_token * prompt_tokens,
    size_t prompt_tokens_count);

llama_rs_status llama_rs_mtp_speculative_process(
    struct llama_rs_mtp_speculative * spec,
    const struct llama_batch * batch);

llama_rs_status llama_rs_mtp_speculative_draft(
    struct llama_rs_mtp_speculative * spec,
    llama_pos n_past,
    llama_token id_last,
    const llama_token * prompt_tokens,
    size_t prompt_tokens_count,
    llama_token * out_tokens,
    size_t out_tokens_capacity,
    size_t * out_tokens_count);

llama_rs_status llama_rs_mtp_speculative_accept(
    struct llama_rs_mtp_speculative * spec,
    uint16_t n_accepted);

/*
 * OpenAI-style chat on the model's own template, for the local server that coding
 * agents connect to. llama.cpp's own chat code renders the request (tools included)
 * with the model's Jinja template and reads the reply back the way that template
 * writes thinking and tool calls, as llama-server does. Nothing here knows a model.
 */
struct llama_rs_chat_templates;
struct llama_rs_chat_oai;

/* The model's chat templates, read once per loaded model. On failure *out_error
 * (if given) holds the reason; free it with llama_rs_string_free. */
llama_rs_status llama_rs_chat_templates_init(
    const struct llama_model * model,
    struct llama_rs_chat_templates ** out_templates,
    char ** out_error);

void llama_rs_chat_templates_free(struct llama_rs_chat_templates * templates);

/* request_json: {"messages": [...], "tools": [...], "tool_choice": ..., "parallel_tool_calls": bool,
 * "enable_thinking": bool}, messages and tools in OpenAI's format.
 * On success *out_info_json is {"prompt", "grammar", "grammar_lazy", "trigger_patterns": [...],
 * "trigger_tokens": [...], "stops": [...], "format"}; on failure it holds the reason.
 * Either way free it with llama_rs_string_free. */
llama_rs_status llama_rs_chat_oai_init(
    const struct llama_rs_chat_templates * templates,
    const struct llama_model * model,
    const char * request_json,
    struct llama_rs_chat_oai ** out_chat,
    char ** out_info_json);

/* Read everything the model wrote so far (text only, the prompt not included).
 * *out_msg_json is an OpenAI assistant message: {"role", "content", "reasoning_content", "tool_calls"}. */
llama_rs_status llama_rs_chat_oai_parse(
    const struct llama_rs_chat_oai * chat,
    const char * text,
    bool is_partial,
    char ** out_msg_json);

void llama_rs_chat_oai_free(struct llama_rs_chat_oai * chat);

void llama_rs_string_free(char * ptr);

#ifdef __cplusplus
}
#endif
