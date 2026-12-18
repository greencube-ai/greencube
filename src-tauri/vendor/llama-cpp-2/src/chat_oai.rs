//! OpenAI-style chat on the model's own template, for a local server that other
//! apps (coding agents) talk to.
//!
//! llama.cpp's own chat code renders the request with the model's Jinja template,
//! tools included, builds the grammar that keeps tool calls well formed, and reads
//! the reply back the way that template writes thinking and tool calls: the same
//! path llama-server takes. Requests and replies cross as JSON strings in OpenAI's
//! format, so this module knows no model and no message shape of its own.

use std::ffi::{c_char, CStr, CString};
use std::ptr::NonNull;

use crate::model::LlamaModel;

/// Takes a string the C side allocated, frees it, and returns its text.
fn take_string(ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the wrapper returns NUL-terminated strings it allocated with malloc.
    let text = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
    unsafe { llama_cpp_sys_2::llama_rs_string_free(ptr) };
    Some(text)
}

/// A model's chat templates, read once per loaded model.
pub struct ChatTemplates {
    ptr: NonNull<llama_cpp_sys_2::llama_rs_chat_templates>,
}

// SAFETY: after construction the templates are only read (rendering takes them by const pointer).
unsafe impl Send for ChatTemplates {}
unsafe impl Sync for ChatTemplates {}

impl ChatTemplates {
    /// # Errors
    /// When the model has no usable chat template; the text says why.
    pub fn new(model: &LlamaModel) -> Result<Self, String> {
        let mut out = std::ptr::null_mut();
        let mut error = std::ptr::null_mut();
        let status = unsafe {
            llama_cpp_sys_2::llama_rs_chat_templates_init(model.model.as_ptr(), &mut out, &mut error)
        };
        let error = take_string(error);
        match NonNull::new(out) {
            Some(ptr) if status == llama_cpp_sys_2::LLAMA_RS_STATUS_OK => Ok(Self { ptr }),
            _ => Err(error.unwrap_or_else(|| format!("chat templates failed ({status})"))),
        }
    }
}

impl Drop for ChatTemplates {
    fn drop(&mut self) {
        unsafe { llama_cpp_sys_2::llama_rs_chat_templates_free(self.ptr.as_ptr()) };
    }
}

/// One rendered request: holds what is needed to read the reply back.
pub struct OaiChat {
    ptr: NonNull<llama_cpp_sys_2::llama_rs_chat_oai>,
}

// SAFETY: parsing only reads the session; it is used by one thread at a time.
unsafe impl Send for OaiChat {}

impl OaiChat {
    /// Renders `request_json` (OpenAI `messages`, `tools`, `tool_choice`,
    /// `parallel_tool_calls`, plus `enable_thinking`). Returns the session and
    /// its JSON: `prompt`, `grammar`, `grammar_lazy`, `trigger_patterns`,
    /// `trigger_tokens`, `stops`, `format`.
    ///
    /// # Errors
    /// A request the template cannot render; the text says why.
    pub fn new(templates: &ChatTemplates, model: &LlamaModel, request_json: &str) -> Result<(Self, String), String> {
        let request = CString::new(request_json).map_err(|_| "the request holds a NUL byte".to_string())?;
        let mut out = std::ptr::null_mut();
        let mut info = std::ptr::null_mut();
        let status = unsafe {
            llama_cpp_sys_2::llama_rs_chat_oai_init(
                templates.ptr.as_ptr(),
                model.model.as_ptr(),
                request.as_ptr(),
                &mut out,
                &mut info,
            )
        };
        let info = take_string(info);
        match (NonNull::new(out), info) {
            (Some(ptr), Some(info)) if status == llama_cpp_sys_2::LLAMA_RS_STATUS_OK => Ok((Self { ptr }, info)),
            (ptr, info) => {
                if let Some(ptr) = ptr {
                    unsafe { llama_cpp_sys_2::llama_rs_chat_oai_free(ptr.as_ptr()) };
                }
                Err(info.unwrap_or_else(|| format!("the template could not render this request ({status})")))
            }
        }
    }

    /// Reads everything written so far as an OpenAI assistant message (JSON):
    /// `content`, `reasoning_content`, `tool_calls`. `partial` while it is still
    /// being written.
    ///
    /// # Errors
    /// Text the template's reader rejects; the text says why.
    pub fn parse(&self, text: &str, partial: bool) -> Result<String, String> {
        let text = CString::new(text.replace('\0', "")).map_err(|_| "NUL in output".to_string())?;
        let mut out = std::ptr::null_mut();
        let status = unsafe {
            llama_cpp_sys_2::llama_rs_chat_oai_parse(self.ptr.as_ptr(), text.as_ptr(), partial, &mut out)
        };
        let out = take_string(out);
        match out {
            Some(json) if status == llama_cpp_sys_2::LLAMA_RS_STATUS_OK => Ok(json),
            other => Err(other.unwrap_or_else(|| format!("could not read the reply ({status})"))),
        }
    }
}

impl Drop for OaiChat {
    fn drop(&mut self) {
        unsafe { llama_cpp_sys_2::llama_rs_chat_oai_free(self.ptr.as_ptr()) };
    }
}
