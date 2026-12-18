//! Inline AI code generation for the Workbench's Code tab. Two modes,
//! both streaming into the tab itself rather than bouncing the person over
//! to the main chat: "create" writes a brand-new file from a prompt (using
//! the blueprint + theme scaffold library in `code_templates`), "edit"
//! rewrites an existing file's content per an instruction. Both reuse the
//! exact same resident chat model and low-level
//! `inference::generate_streaming` token callback the main chat uses — this
//! is not a second model, just a leaner prompt with no conversation history,
//! memory, or tool orchestration attached, since none of that applies to
//! "write this file."
//!
//! See `code_templates` for why "create" leans this heavily on scaffolds: a
//! small local model asked to invent a whole page's structure AND its CSS
//! AND its copy from nothing tends to wander. Handing it a blueprint (the
//! structure) and a theme (the look) already assembled turns most of the
//! job into swapping placeholder content for real content — a puzzle, not a
//! from-scratch build — which is both faster and far more consistent on
//! weaker hardware.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::code_templates::{self, Blueprint, Theme};
use crate::commands::AppState;

/// Clears `code_gen_active` when dropped, on every exit path — the early
/// `return Err(...)`s in `generate_code` below make a manual clear-before-
/// every-return easy to miss one of. Without this, the *client-side* "only
/// one generation at a time" gate (`generating` state, which disables the
/// Generate button) is the only thing preventing overlap — harmless in
/// normal use, but a page reload or a second browser tab leaves the backend
/// with no memory that a generation is in flight, so a second call can
/// start a THIRD generation queued behind the model lock. Once the first
/// one is stopped and releases the lock, that queued call runs `generate_code`
/// again, which resets the stop flag to false at its own start — so from
/// the person's perspective, clicking Stop appears to do nothing: the
/// generation they were watching stops, and a different one silently takes
/// over.
struct GenerationGuard(Arc<std::sync::atomic::AtomicBool>);
impl Drop for GenerationGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct QueueGenerationGuard {
    app: AppHandle,
    coordinator: crate::work_queue::WorkCoordinator,
    ticket_id: String,
}

impl Drop for QueueGenerationGuard {
    fn drop(&mut self) {
        let _ =
            crate::work_queue::complete_with_event(&self.app, &self.coordinator, &self.ticket_id);
    }
}

#[derive(Serialize, Clone)]
pub struct CodeTemplateInfo {
    pub id: String,
    pub label: String,
    pub hint: String,
    pub default_filename: String,
    pub language: String,
}

#[derive(Default, Clone)]
struct GenerationProgress {
    phase: String,
    planned_files: Vec<String>,
    current_file: Option<String>,
    completed_files: usize,
}

fn generation_progress() -> &'static Mutex<GenerationProgress> {
    static PROGRESS: OnceLock<Mutex<GenerationProgress>> = OnceLock::new();
    PROGRESS.get_or_init(|| Mutex::new(GenerationProgress::default()))
}

#[derive(Serialize)]
pub struct CodeGenerationStatus {
    pub active: bool,
    pub stopping: bool,
    pub phase: String,
    pub planned_files: Vec<String>,
    pub current_file: Option<String>,
    pub completed_files: usize,
    pub total_files: usize,
}

/// Lists the blueprint library (structures) — not yet crossed with themes,
/// since nothing in the UI currently drives a manual picker with this; it
/// exists for API completeness and any future picker. Every blueprint here
/// renders as HTML; a request that doesn't match any of them (e.g. "write a
/// Python script") falls through to freeform generation with no scaffold at
/// all, handled directly in `generate_code`.
#[tauri::command]
pub fn list_code_templates() -> Vec<CodeTemplateInfo> {
    code_templates::BLUEPRINTS
        .iter()
        .map(|blueprint| CodeTemplateInfo {
            id: blueprint.id.to_string(),
            label: blueprint.label.to_string(),
            hint: blueprint.hint.to_string(),
            default_filename: blueprint.default_filename.to_string(),
            language: "html".to_string(),
        })
        .collect()
}

/// Lets a remounted Code workspace reconnect to generation that is still
/// running in the Rust process. This happens during Vite hot reloads and when
/// the person leaves and re-enters the Code tab; React state is new, while the
/// generation thread correctly keeps running.
#[tauri::command]
pub fn get_code_generation_status(state: State<AppState>) -> CodeGenerationStatus {
    let progress = generation_progress()
        .lock()
        .map(|value| value.clone())
        .unwrap_or_default();
    CodeGenerationStatus {
        active: state.code_gen_active.load(Ordering::SeqCst),
        stopping: state.code_gen_stop.load(Ordering::Relaxed),
        phase: progress.phase,
        total_files: progress.planned_files.len(),
        planned_files: progress.planned_files,
        current_file: progress.current_file,
        completed_files: progress.completed_files,
    }
}

/// Pulls out the file content the model actually meant to produce, tolerating
/// three failure modes small local models exhibit despite being told "output
/// only the file, no fences, no commentary": wrapping the answer in a
/// ```fenced code block, echoing the same content again after the fence
/// closes, and — on a slow local model working against a tight context
/// window — generation genuinely stopping (Stop clicked, or the context
/// filled up) before the model ever got to write the closing fence at all.
/// Rather than requiring the WHOLE output to be one wrapped block (which a
/// trailing echo OR a missing close both break), this grabs the content
/// after the FIRST opening fence if one exists anywhere, up to a matching
/// close if there is one (dropping any repeated echo or commentary tacked on
/// after it) — or to the end of the text if there isn't, since a visible
/// ```lang literal left at the top of a saved file is worse than an
/// incomplete-but-clean one. Falls back to the full trimmed text when
/// there's no fence at all.
fn extract_primary_content(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        let after_lang = after_open
            .find('\n')
            .map(|i| &after_open[i + 1..])
            .unwrap_or(after_open);
        let body = match after_lang.find("```") {
            Some(end) => after_lang[..end].trim(),
            None => after_lang.trim(),
        };
        if !body.is_empty() {
            return body.to_string();
        }
    }
    trimmed.to_string()
}

fn build_create_prompt(user_prompt: &str, blueprint: Option<(&Blueprint, &Theme)>) -> String {
    let scaffold_block = blueprint
        .map(|(blueprint, theme)| {
            let scaffold = code_templates::render_scaffold(blueprint, theme);
            format!(
                "\nAdapt this reference — same classes, same theme. Replace placeholder headings, copy, numbers, and links with real content matching the task. Keep the structure unless the task needs a new section.\n\n```html\n{scaffold}\n```\n"
            )
        })
        .unwrap_or_default();
    let extra_rules = blueprint
        .map(|(blueprint, _)| blueprint.extra_rules)
        .unwrap_or("");
    format!(
        "You are an expert software engineer writing a brand-new file in a local, offline code editor.\n\n\
         Task: {user_prompt}\n\
         {scaffold_block}\n\
         Rules:\n\
         - Output ONLY the final file content — no explanation, no markdown code fences, no commentary before or after.\n\
         - The file must be complete and ready to save exactly as written.\n\
         {extra_rules}\n\n\
         Begin the file content now:\n"
    )
}

fn build_edit_prompt(existing_content: &str, language: &str, instruction: &str) -> String {
    format!(
        "You are an expert software engineer editing an existing file in a local, offline code editor.\n\n\
         Current file ({language}):\n\
         ```{language}\n{existing_content}\n```\n\n\
         Requested change: {instruction}\n\n\
         Rules:\n\
         - Output the COMPLETE updated file content, incorporating the requested change.\n\
         - Output ONLY the file content — no explanation, no markdown code fences, no commentary before or after.\n\
         - Preserve the existing structure and style except where the change requires otherwise.\n\n\
         Begin the updated file content now:\n"
    )
}

/// Stems this common as filenames are useless as a match signal — almost
/// any request to create a NEW page mentions the word "page" itself ("add a
/// contact page"), and a default like `page.html`/`app.html` existing from
/// an earlier request would otherwise make "page"/"app" match nearly every
/// future prompt and silently overwrite it instead of creating something
/// new. Real, meaningful page names (portfolio, pricing, contact...) don't
/// have this problem — this denylist exists specifically for the generic
/// fallback names this library hands out, not for anything a person typed.
const GENERIC_STEM_DENYLIST: &[&str] = &[
    "page", "app", "index", "home", "site", "file", "untitled", "new", "main",
];

/// "Find" half of "the AI finds or creates the file": before starting a
/// brand-new file, check whether the prompt is actually describing a change
/// to a page that already exists in this project, so "update the homepage
/// title" edits `index.html` instead of spawning a second, disconnected
/// page. Deliberately simple (substring match on the file's name with its
/// extension and separators stripped) — the same style this app already
/// uses to classify intent elsewhere, not a second model call.
fn resolve_existing_file_match(
    prompt_lower: &str,
    existing: &[crate::code_project::CodeProjectFileEntry],
) -> Option<String> {
    const HOMEPAGE_SIGNALS: &[&str] = &[
        "homepage",
        "home page",
        "index page",
        "main page",
        "landing page",
        "the home",
    ];
    if HOMEPAGE_SIGNALS.iter().any(|s| prompt_lower.contains(s)) {
        if let Some(index_file) = existing.iter().find(|f| {
            f.name
                .rsplit_once('.')
                .map(|(stem, _)| stem)
                .unwrap_or(&f.name)
                .eq_ignore_ascii_case("index")
        }) {
            return Some(index_file.name.clone());
        }
    }
    existing.iter().find_map(|f| {
        let stem = f
            .name
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(&f.name)
            .to_lowercase()
            .replace(['-', '_'], " ");
        if GENERIC_STEM_DENYLIST.contains(&stem.as_str()) {
            return None;
        }
        (stem.len() >= 3 && prompt_lower.contains(&stem)).then(|| f.name.clone())
    })
}

#[derive(Serialize, Clone)]
struct CodeGenDoneEvent {
    content: String,
    file_name: String,
    action: &'static str, // "created" | "edited" | "project" | "plan" | "review"
    language: String,
    detected_template: Option<String>,
    files_changed: Vec<String>,
    /// Plan mode: the files the AI would touch, and nothing was written.
    plan: Vec<PlannedFileInfo>,
    /// Manual mode: prepared changes waiting to be accepted.
    pending_review: Option<crate::code_review::PendingReviewSummary>,
    /// What the engine said while writing, outside the code.
    notes: Option<String>,
}

#[derive(Serialize, Clone)]
struct PlannedFileInfo {
    file_name: String,
    language: String,
    brief: String,
}

#[derive(Serialize, Clone)]
struct CodeGenPlanEvent {
    files: Vec<PlannedFileInfo>,
    /// How many files the planner wanted, when that was more than this machine's
    /// cap allowed. None when the whole plan is being built.
    trimmed_from: Option<usize>,
}

#[derive(Serialize, Clone)]
struct CodeGenStepEvent {
    index: usize,
    total: usize,
    file_name: String,
    brief: String,
    /// Lines added and removed against what was there before, so a build says
    /// how much it actually changed instead of only naming files.
    #[serde(default)]
    added: usize,
    #[serde(default)]
    removed: usize,
}

/// How many lines this rewrite adds and takes away.
///
/// Counted as a multiset of lines rather than a true diff: moving a block is
/// then free (which is what a reader wants from a headline number), and it
/// stays linear on files of any size. A brand-new file is all additions.
pub(crate) fn line_change_counts(previous: Option<&str>, next: &str) -> (usize, usize) {
    let mut before: HashMap<&str, usize> = HashMap::new();
    if let Some(previous) = previous {
        for line in previous.lines() {
            *before.entry(line).or_insert(0) += 1;
        }
    }
    let mut added = 0usize;
    for line in next.lines() {
        match before.get_mut(line) {
            Some(count) if *count > 0 => *count -= 1,
            _ => added += 1,
        }
    }
    let removed = before.values().copied().sum();
    (added, removed)
}

fn reset_generation_progress(phase: &str) {
    if let Ok(mut progress) = generation_progress().lock() {
        *progress = GenerationProgress {
            phase: phase.to_string(),
            ..GenerationProgress::default()
        };
    }
}

fn set_generation_plan(files: &[crate::pro_plan::PlannedFile]) {
    if let Ok(mut progress) = generation_progress().lock() {
        progress.phase = "generating".to_string();
        progress.planned_files = files.iter().map(|file| file.file_name.clone()).collect();
        progress.current_file = None;
        progress.completed_files = 0;
    }
}

fn set_generation_step(file_name: Option<&str>, completed_files: usize) {
    if let Ok(mut progress) = generation_progress().lock() {
        progress.current_file = file_name.map(str::to_string);
        progress.completed_files = completed_files;
    }
}

const MAX_EDIT_INPUT_CHARS: usize = 20_000;
/// The floor for how much of an existing file we hand back for a rewrite, so a
/// small window is never stricter than the old fixed rule.
const MAX_PROJECT_UPDATE_INPUT_CHARS: usize = 6_000;

/// How big a file this machine can rewrite whole, taken from the window the
/// engine actually has. The file is paid for TWICE — once read, once written
/// back — plus about a thousand tokens of instructions, at roughly three
/// characters per token.
///
/// A flat 6,000 characters refused any real game or page on every machine, with
/// no way past it: a user could not fix their own Pong game because game.js was
/// longer than that, and every attempt returned the same refusal (2026-09-20).
/// The largest window the Code tab works in: 8,192 on machines without a usable card,
/// where it was measured (both the 4,096 it shipped with and 8,192 passed the calendar,
/// 12 Nov), the engine's own window up to 32,768 on stronger ones. A 4090 was held to a
/// laptop's 8,192 (audit, 14 Nov).
pub(crate) fn code_window_cap() -> u32 {
    if crate::commands::chat_engine_codes_here() { 8_192 } else { 32_768 }
}

fn project_rewrite_budget_chars(
    loaded_state: &Arc<std::sync::Mutex<Option<crate::commands::LoadedState>>>,
) -> usize {
    let window = loaded_state
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|loaded| loaded.context_size()))
        .unwrap_or(4_096)
        .min(code_window_cap());
    let usable = window.saturating_sub(1_000) as usize;
    (usable * 3 / 2).max(MAX_PROJECT_UPDATE_INPUT_CHARS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CodeScanState {
    Normal,
    SingleQuoted,
    DoubleQuoted,
    Template,
    LineComment,
    BlockComment,
    RustRawString(usize),
}

fn rust_char_literal_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut escaped = false;
    let end = (start + 10).min(bytes.len());
    for (index, byte) in bytes.iter().enumerate().take(end).skip(start + 1) {
        if *byte == b'\n' || *byte == b'\r' {
            return None;
        }
        if escaped {
            escaped = false;
        } else if *byte == b'\\' {
            escaped = true;
        } else if *byte == b'\'' {
            return Some(index);
        }
    }
    None
}

fn validate_brace_structure(content: &str, language: &str) -> Result<(), String> {
    let bytes = content.as_bytes();
    let mut state = CodeScanState::Normal;
    let mut brace_depth = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        let next = bytes.get(index + 1).copied();
        match state {
            CodeScanState::Normal => {
                if byte == b'/' && next == Some(b'/') {
                    state = CodeScanState::LineComment;
                    index += 2;
                    continue;
                }
                if byte == b'/' && next == Some(b'*') {
                    state = CodeScanState::BlockComment;
                    index += 2;
                    continue;
                }
                if language == "rust" && byte == b'r' {
                    let mut quote = index + 1;
                    while bytes.get(quote) == Some(&b'#') {
                        quote += 1;
                    }
                    if bytes.get(quote) == Some(&b'"') {
                        state = CodeScanState::RustRawString(quote - index - 1);
                        index = quote + 1;
                        continue;
                    }
                }
                match byte {
                    b'\'' if language == "rust" => {
                        if rust_char_literal_end(bytes, index).is_some() {
                            state = CodeScanState::SingleQuoted;
                        }
                    }
                    b'\'' => state = CodeScanState::SingleQuoted,
                    b'"' => state = CodeScanState::DoubleQuoted,
                    b'`' if matches!(
                        language,
                        "javascript" | "javascriptreact" | "typescript" | "typescriptreact"
                    ) =>
                    {
                        state = CodeScanState::Template;
                    }
                    b'{' => brace_depth += 1,
                    b'}' if brace_depth == 0 => {
                        return Err("an unmatched closing brace".to_string());
                    }
                    b'}' => brace_depth -= 1,
                    _ => {}
                }
            }
            CodeScanState::SingleQuoted => {
                if byte == b'\\' {
                    index += 2;
                    continue;
                }
                if byte == b'\'' {
                    state = CodeScanState::Normal;
                }
            }
            CodeScanState::DoubleQuoted | CodeScanState::Template => {
                if byte == b'\\' {
                    index += 2;
                    continue;
                }
                let closing = if state == CodeScanState::Template {
                    b'`'
                } else {
                    b'"'
                };
                if byte == closing {
                    state = CodeScanState::Normal;
                }
            }
            CodeScanState::LineComment => {
                if byte == b'\n' {
                    state = CodeScanState::Normal;
                }
            }
            CodeScanState::BlockComment => {
                if byte == b'*' && next == Some(b'/') {
                    state = CodeScanState::Normal;
                    index += 2;
                    continue;
                }
            }
            CodeScanState::RustRawString(hashes) => {
                if byte == b'"'
                    && (0..hashes).all(|offset| bytes.get(index + 1 + offset) == Some(&b'#'))
                {
                    state = CodeScanState::Normal;
                    index += hashes + 1;
                    continue;
                }
            }
        }
        index += 1;
    }

    if brace_depth != 0 {
        return Err(format!("{brace_depth} unclosed curly brace(s)"));
    }
    if !matches!(state, CodeScanState::Normal | CodeScanState::LineComment) {
        return Err("an unfinished string or block comment".to_string());
    }
    Ok(())
}

fn validate_generated_file(content: &str, language: &str) -> Result<(), String> {
    // The change format's own markers are never part of a file: a repair once wrote
    // "<<<<<<< SEARCH" into app.js as its first line (robot B03, 17 Nov).
    if content.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>")
    }) {
        return Err("The change still held its edit markers (<<<<<<< / >>>>>>>). No file was changed.".to_string());
    }
    if language == "json" {
        serde_json::from_str::<serde_json::Value>(content).map_err(|error| {
            format!("The local model produced invalid JSON ({error}). No file was changed.")
        })?;
        return Ok(());
    }
    if matches!(
        language,
        "css"
            | "javascript"
            | "javascriptreact"
            | "typescript"
            | "typescriptreact"
            | "rust"
            | "go"
            | "java"
            | "c"
            | "cpp"
            | "csharp"
            | "swift"
    ) {
        validate_brace_structure(content, language).map_err(|error| {
            format!(
                "The local model produced structurally incomplete {language} ({error}). No file was changed."
            )
        })?;
    }
    if language == "python" {
        let last_line = content.lines().rev().find(|line| !line.trim().is_empty());
        if last_line.is_some_and(|line| {
            let line = line.trim_end();
            line.ends_with(':') || line.ends_with('\\')
        }) {
            return Err(
                "The local model stopped in the middle of a Python block or continuation. No file was changed."
                    .to_string(),
            );
        }
    }
    if language != "html" {
        return Ok(());
    }

    let lower = crate::text_safe::lower(&content);
    // Full documents must reach their closing tag before they are written.
    // Plain HTML fragments are also valid workspace files, so do not require
    // every `.html` file to contain a document wrapper.
    let looks_like_document = lower.contains("<!doctype html") || lower.contains("<html");
    if looks_like_document && !lower.contains("</html>") {
        return Err(
            "The local model stopped before it finished the HTML document. No file was changed — try again or use a smaller request."
                .to_string(),
        );
    }
    Ok(())
}

/// Whether engines that think by default may think before writing code. Off
/// unless someone turns it on in Settings. Measured 2026-09-28 on the 20 hard
/// coding tasks: Qwen3.5 4B passed 12 with thinking closed and 8 with it open,
/// in half the time; three of its losses were thinking that used the whole
/// budget before a line of code. Qwen3.5 9B barely thinks here either way
/// (13 vs 12). Engines that do not think are unaffected.
static CODE_THINKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The saved choice, under this key in the app settings.
pub const CODE_THINKING_SETTING: &str = "code_thinking";

pub fn set_code_thinking(on: bool) {
    CODE_THINKING.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn code_thinking() -> bool {
    CODE_THINKING.load(std::sync::atomic::Ordering::Relaxed)
}

/// Close thinking before the answer, as Chat does, unless it was turned on.
/// Decided from the engine's own chat template, so it covers any engine that
/// thinks, not a list of names.
fn close_thinking_for_code(model: &llama_cpp_2::model::LlamaModel, model_path: &str, prompt: &mut String) {
    if !code_thinking() && crate::commands::wants_empty_think_block(Some(model), model_path, prompt) {
        prompt.push_str("<think>\n\n</think>\n\n");
    }
}

fn code_model_prompt_for_model(
    model: Option<&llama_cpp_2::model::LlamaModel>,
    model_path: &str,
    instruction: &str,
    allow_thinking: bool,
) -> String {
    let mut system = "You are an expert software engineer working in a local code editor. \
        Follow the file-writing instructions exactly. Produce complete, runnable code and \
        finish every structure you open."
        .to_string();
    // Gemma 4 enables chain-of-thought only when `<|think|>` opens the system prompt.
    if allow_thinking && crate::models::ChatFormat::for_model_path(model_path).is_gemma() {
        system.insert_str(0, "<|think|>\n");
    }
    // An engine's own template can fail in llama.cpp's renderer (Gemma 4's does on
    // every prompt); chat then writes the turns with GreenCube's adapter, and so does Code.
    crate::models::render_chat_prompt(model, model_path, &system, &[], instruction)
        .or_else(|_| crate::models::render_chat_prompt(None, model_path, &system, &[], instruction))
        .expect("fallback chat adapters are infallible")
}

fn code_model_prompt(model_path: &str, instruction: &str) -> String {
    code_model_prompt_for_model(None, model_path, instruction, code_thinking())
}

fn head_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn tail_chars(text: &str, max_chars: usize) -> String {
    let char_count = text.chars().count();
    text.chars()
        .skip(char_count.saturating_sub(max_chars))
        .collect()
}

fn code_continuation_prompt(
    model_path: &str,
    continuation_summary: &str,
    original_instruction: &str,
    content_so_far: &str,
    output_language: &str,
    thinking_closed: bool,
) -> String {
    let original = head_chars(original_instruction, 800);
    let mut tail = tail_chars(content_so_far, 3_500);
    if thinking_closed {
        tail.insert_str(0, "<think>\n\n</think>\n\n");
    }
    let system = if output_language == "project-plan" {
        "You are continuing a project file plan that was cut off. Continue from exactly where \
         the existing plan stops. Output only missing `relative/path.ext | brief` lines, do not \
         repeat earlier lines, and finish with PROJECT_PLAN_COMPLETE on its own final line."
    } else {
        "You are continuing a code file that was cut off before it finished. Continue from \
         exactly where the existing content stops. Output only the missing file content: do not \
         restart, repeat, explain, or use markdown fences. Close every open structure and finish \
         the complete runnable file."
    };
    crate::models::render_continuation_prompt(
        model_path,
        system,
        &format!(
            "TARGET SUMMARY:\n{continuation_summary}\nORIGINAL INSTRUCTION START:\n{original}"
        ),
        &tail,
    )
}

/// What the engine SAID while writing a file: the words before and after the
/// code, and between change blocks. It is sometimes the most useful part —
/// "open it in Chrome", "tell me if you want sound" — and was thrown away with
/// the scaffolding, so the person never saw it (Hector, 2026-09-27).
fn engine_words_outside_code(raw: &str) -> Option<String> {
    let text = crate::commands::strip_leaked_reasoning(raw);
    let mut kept = String::new();
    let mut in_fence = false;
    let mut in_block = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if trimmed.starts_with("<<<<<<<") {
            in_block = true;
            continue;
        }
        if trimmed.starts_with(">>>>>>>") {
            in_block = false;
            continue;
        }
        if in_fence || in_block || trimmed.is_empty() {
            continue;
        }
        let lower = crate::text_safe::lower(&trimmed);
        // Filler that only introduces the code.
        let filler = trimmed.ends_with(':')
            || ["here is", "here's", "sure", "certainly", "below is", "the complete", "the updated", "the full", "this file"]
                .iter()
                .any(|start| lower.starts_with(start));
        if filler {
            continue;
        }
        if !kept.is_empty() {
            kept.push(' ');
        }
        kept.push_str(trimmed);
    }
    let kept = kept.trim().to_string();
    // A code file with no fence at all is all code: nothing was said.
    if !text.contains("```") && !text.contains("<<<<<<<") {
        return None;
    }
    (kept.chars().count() >= 20).then(|| kept.chars().take(500).collect())
}

/// The file a generation label is about: "Finish the complete target file
/// game.js (javascript) for: …" → "game.js".
fn file_name_in(label: &str) -> String {
    label
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | ':' | '"')))
        .find(|word| {
            word.contains('.')
                && !word.ends_with('.')
                && word.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
        .unwrap_or("a file")
        .to_string()
}

/// What the engine said during this build, for the message at the end.
fn engine_notes() -> &'static Mutex<Vec<String>> {
    static NOTES: std::sync::OnceLock<Mutex<Vec<String>>> = std::sync::OnceLock::new();
    NOTES.get_or_init(|| Mutex::new(Vec::new()))
}

fn remember_engine_words(file_name: &str, raw: &str) {
    if let Some(words) = engine_words_outside_code(raw) {
        if let Ok(mut notes) = engine_notes().lock() {
            if !notes.iter().any(|note| note.ends_with(&words)) {
                notes.push(format!("{file_name}: {words}"));
            }
        }
    }
}

/// The notes gathered so far, emptied: "Notes from the AI" under the result.
pub(crate) fn take_engine_notes() -> Option<String> {
    let notes = std::mem::take(&mut *engine_notes().lock().ok()?);
    if notes.is_empty() {
        return None;
    }
    let list = notes.iter().map(|note| format!("- {note}")).collect::<Vec<_>>().join("\n");
    Some(format!("**Notes from the AI**\n{list}"))
}

fn cleaned_generated_content(raw: &str, language: &str) -> String {
    let without_reasoning = crate::commands::strip_leaked_reasoning(raw);
    let cleaned = crate::commands::strip_model_control_tokens_for_code(without_reasoning);
    if language == "markdown" {
        cleaned.trim().to_string()
    } else {
        extract_primary_content(&cleaned)
    }
}

/// Drops a first line that is only the file's own name ("game.js", "**game.js**").
/// A small engine writes it as a heading; in a script it is code, and the
/// undefined name stops the whole file, so every button on the page is dead
/// (E2B, 2026-10-21: 6 of 6 sites and games). A name inside a comment is kept.
fn without_file_name_line(content: &str, file_name: &str) -> String {
    let (first, rest) = content.split_once('\n').unwrap_or((content, ""));
    let bare = first.trim().trim_matches(|c: char| matches!(c, '*' | '`' | '#' | ':') || c.is_whitespace());
    let base = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or(path).to_ascii_lowercase();
    let named = !bare.contains(' ') && base(bare) == base(file_name);
    if named && !rest.trim().is_empty() {
        rest.trim_start_matches(['\r', '\n']).to_string()
    } else {
        content.to_string()
    }
}

fn has_unfinished_html_document(content: &str) -> bool {
    let lower = crate::text_safe::lower(&content);
    (lower.contains("<!doctype html") || lower.contains("<html")) && !lower.contains("</html>")
}

/// A page with the closing tags it is missing added: an open script, then
/// the body, then the document.
fn html_closed(content: &str) -> String {
    let lower = crate::text_safe::lower(&content);
    let mut closed = content.trim_end().to_string();
    if lower.matches("<script").count() > lower.matches("</script>").count() {
        closed.push_str("\n</script>");
    }
    if lower.contains("<body") && !lower.contains("</body>") {
        closed.push_str("\n</body>");
    }
    if !lower.contains("</html>") {
        closed.push_str("\n</html>");
    }
    closed.push('\n');
    closed
}

/// A project plan is one short line per file. 48 files at roughly 30 tokens a
/// line is under 1,500 tokens, so a plan never needs the whole context window.
/// Letting it take the window is what turned a small model's ramble into a
/// 6.5-minute first round on a CPU (2026-09-13: 15,134 characters, no plan).
const PLAN_MAX_TOKENS: u32 = 1_536;

/// A continuation round that adds less than this did not move the output
/// forward. Asking again gets the same nothing: that run spent seven rounds
/// adding zero characters because the window was already full.
const MIN_CONTINUATION_PROGRESS_CHARS: usize = 16;

/// What a plan round produced, decided after its single pass.
///
/// A plan never gets a continuation round. PLAN_MAX_TOKENS already fits the
/// largest plan allowed, so hitting it means the model is rambling, and asking
/// it to go on only buys more ramble: on 2026-09-13 Gemma on a CPU spent five
/// three-minute rounds adding 7,000 characters each to a bakery site's plan.
fn finish_project_plan(content: &str) -> Result<String, String> {
    if let Some(plan) = plan_up_to_end_marker(content) {
        return Ok(plan);
    }
    salvage_project_plan(content).ok_or_else(|| {
        "The AI started writing the project instead of planning its files first, so nothing was changed. Try again, or describe it in fewer words."
            .to_string()
    })
}

/// Everything up to the completion marker. Models often write the marker and
/// then keep talking, which used to hide a finished plan behind the chatter.
fn plan_up_to_end_marker(content: &str) -> Option<String> {
    let mut kept = Vec::new();
    for line in content.lines() {
        if line.trim() == crate::pro_plan::PROJECT_PLAN_END_MARKER {
            if crate::pro_plan::parse_plan(&kept.join("
")).is_empty() {
                return None;
            }
            kept.push(crate::pro_plan::PROJECT_PLAN_END_MARKER);
            return Some(kept.join("
"));
        }
        kept.push(line);
    }
    None
}

fn generation_token_budget(output_language: &str, context_window: u32) -> u32 {
    if output_language == "project-plan" {
        context_window.min(PLAN_MAX_TOKENS)
    } else {
        context_window
    }
}

fn continuation_made_progress(previous_chars: usize, current_chars: usize) -> bool {
    current_chars >= previous_chars + MIN_CONTINUATION_PROGRESS_CHARS
}

/// A plan cut off before its end marker is still usable when it already lists
/// files: keep those lines and close it, instead of discarding real work.
fn salvage_project_plan(content: &str) -> Option<String> {
    let files = crate::pro_plan::parse_plan(content);
    if files.is_empty() {
        return None;
    }
    let mut lines = files
        .iter()
        .map(|file| format!("{} | {}", file.file_name, file.brief))
        .collect::<Vec<_>>();
    lines.push(crate::pro_plan::PROJECT_PLAN_END_MARKER.to_string());
    Some(lines.join("\n"))
}

/// Runs ONE generation pass with `model_path` against `final_prompt` and
/// returns the model's cleaned-up output. This is the only place actual
/// token generation happens — the single-file create/edit path and every
/// step of a planned multi-file project both call through here, so
/// "generate, then clean the raw output" has one implementation, not two
/// that could quietly drift apart. Writing the result to disk is the
/// caller's job, since what "done" means (a fresh file vs. an overwrite,
/// what filename) differs between them.
/// Code that has stopped being code: the last 120 lines are no more than three
/// different lines over and over (">>>>>>> REPLACE", or one edit block again
/// and again). Stricter than the chat's check, because a real file can hold
/// forty identical rows (a game's level map); no real file holds 120 lines of
/// three.
fn code_is_looping(text: &str) -> bool {
    const LINES: usize = 120;
    let lines: Vec<&str> = text.lines().rev().map(str::trim).filter(|line| !line.is_empty()).take(LINES).collect();
    if lines.len() < LINES {
        return false;
    }
    let mut distinct: Vec<&str> = Vec::new();
    for line in lines {
        if !distinct.contains(&line) {
            distinct.push(line);
            if distinct.len() > 3 {
                return false;
            }
        }
    }
    true
}

fn run_one_file_generation(
    app: &AppHandle,
    loaded_state: &Arc<std::sync::Mutex<Option<crate::commands::LoadedState>>>,
    stop_flag: &Arc<std::sync::atomic::AtomicBool>,
    model_path: &str,
    final_prompt: &str,
    output_language: &str,
    continuation_summary: &str,
    emit_tokens: bool,
    observer: Option<&dyn Fn(ProjectProgressEvent)>,
) -> Result<String, String> {
    crate::commands::ensure_model_loaded(loaded_state, model_path)?;

    let loaded_guard = loaded_state
        .lock()
        .map_err(|e| format!("Model lock error: {e}"))?;
    let loaded = loaded_guard
        .as_ref()
        .ok_or_else(|| "No local model is loaded.".to_string())?;

    let mut full_response = String::new();
    const FLUSH_AT_CHARS: usize = 24;
    const MAX_GENERATION_ROUNDS: usize = 8;
    let context_window = loaded.context_size().min(code_window_cap());
    let token_budget = generation_token_budget(output_language, context_window);
    let mut next_prompt = code_model_prompt_for_model(Some(loaded.model()), model_path, final_prompt, code_thinking());
    close_thinking_for_code(loaded.model(), model_path, &mut next_prompt);
    // A continuation reopens the engine's turn; it has to stay closed there too.
    let thinking_closed = next_prompt.ends_with("</think>\n\n");
    let mut previous_chars = 0usize;

    for round in 0..MAX_GENERATION_ROUNDS {
        // Batch streamed tokens instead of emitting (and re-rendering) on every
        // single one — long code generations otherwise make the webview sluggish.
        let mut pending_chunk = String::new();
        // The chat's loop check, here too: asked to add a habit tracker,
        // Mellum wrote ">>>>>>> REPLACE" line after line for 19 minutes and
        // more, and each cap reached was taken as a file still being written
        // (Hector's screen, 2026-10-24).
        let mut looped = false;
        let mut since_check = 0usize;
        let round_start = full_response.len();
        let stop_reason = crate::inference::generate_streaming(
            loaded.backend(),
            loaded.model(),
            &next_prompt,
            token_budget,
            context_window,
            None,
            |token| {
                full_response.push_str(&token);
                since_check += 1;
                if since_check >= 32 {
                    since_check = 0;
                    if code_is_looping(&full_response) {
                        looped = true;
                        return false;
                    }
                }
                if emit_tokens || observer.is_some() {
                    pending_chunk.push_str(&token);
                    if pending_chunk.len() >= FLUSH_AT_CHARS {
                        if emit_tokens {
                            app.emit("code-gen-token", pending_chunk.as_str()).ok();
                        }
                        if let Some(observer) = observer {
                            observer(ProjectProgressEvent::Output {
                                chunk: pending_chunk.clone(),
                            });
                        }
                        pending_chunk.clear();
                    }
                }
                !stop_flag.load(Ordering::Relaxed)
            },
        )
        .map_err(|e| {
            // Same recovery as chat: a failure inside the graphics card means
            // the card is full, and the processor can still do the work. Mark
            // it so the next load skips the card, and say what happened rather
            // than repeating "Failed to run prefill batch" forever (a real
            // user, 2026-09-20, could not build anything until they restarted).
            let message = e.to_string();
            let engine_refused = message.contains("Failed to run prefill batch")
                || message.contains("Failed to run forward pass");
            if engine_refused && loaded.on_gpu() {
                crate::runtime::disable_gpu_offload();
                log::warn!("Code generation failed inside the GPU ({message}); staying on the processor");
                return "Your graphics card ran out of room part-way through, so GreenCube will \
                        use the processor instead — it is slower, and it works. Try that again."
                    .to_string();
            }
            // Never silent: these used to reach the screen as a raw engine
            // error and not reach the log at all (2026-09-26).
            log::warn!("Code generation failed: {message}");
            if engine_refused {
                return "The AI engine stopped part-way through. Try again — if it keeps happening, pick another engine in the menu under the message box."
                    .to_string();
            }
            message
        })?;
        if !pending_chunk.is_empty() {
            if emit_tokens {
                app.emit("code-gen-token", pending_chunk.as_str()).ok();
            }
            if let Some(observer) = observer {
                observer(ProjectProgressEvent::Output {
                    chunk: pending_chunk.clone(),
                });
            }
        }
        if stop_flag.load(Ordering::Relaxed) {
            drop(loaded_guard);
            return Err("Generation stopped. No file was changed.".to_string());
        }
        if looped {
            log::info!("Code generation round {} stopped: the engine was repeating itself", round + 1);
            if let Some(kept) = crate::commands::without_repeated_tail(&full_response) {
                full_response = kept;
            }
        }
        // A continuation that started the file over: the budget tracker's app.js ran into the
        // cap and round 2 began again from the top, so every declaration came twice and the
        // page never loaded (robot, Cube 4B, 14 Nov).
        if round > 0 && !matches!(output_language, "project-plan" | "edit") && round_start <= full_response.len() {
            if let Some(stitched) = restarted_continuation_stitched(&full_response[..round_start], &full_response[round_start..]) {
                log::info!("Code generation round {}: the engine started the file over; joined at the cut instead", round + 1);
                full_response = stitched;
            }
        }

        let mut current_content = cleaned_generated_content(&full_response, output_language);
        let file_name = file_name_in(continuation_summary);
        if !matches!(output_language, "project-plan" | "edit" | "markdown") && file_name != "a file" {
            current_content = without_file_name_line(&current_content, &file_name);
        }
        if current_content.trim().is_empty() {
            drop(loaded_guard);
            return Err(
                "The local model didn't produce any content — try again or rephrase the request."
                    .to_string(),
            );
        }

        let unfinished_html = has_unfinished_html_document(&current_content);
        let unfinished_plan = output_language == "project-plan"
            && !crate::pro_plan::plan_has_end_marker(&current_content);
        // A hard context cap is never proof of completion, even if the model
        // happened to close a markdown fence just before the last token.
        let hit_cap = stop_reason == crate::inference::StreamStop::Cap;
        log::info!(
            "Code generation round {} stopped with {:?}; chars={}, unfinished_html={}, unfinished_plan={}",
            round + 1,
            stop_reason,
            current_content.len(),
            unfinished_html,
            unfinished_plan
        );

        if output_language == "project-plan" {
            drop(loaded_guard);
            return finish_project_plan(&current_content);
        }

        // A loop is never continued: another round only writes more of it.
        if looped || (!unfinished_html && !unfinished_plan && !hit_cap) {
            drop(loaded_guard);
            if output_language != "edit" {
                remember_engine_words(&file_name_in(continuation_summary), &full_response);
            }
            return Ok(current_content);
        }

        let stalled = round > 0 && !continuation_made_progress(previous_chars, current_content.len());
        previous_chars = current_content.len();
        // The engine ended the page itself and has nothing to add: only the
        // closing tags are missing, and the page is kept with them added.
        // Mellum's game page stopped at 910 characters without </html> twice,
        // and six minutes of building were thrown away (robot, 2026-10-26).
        if stalled && unfinished_html && !hit_cap && !unfinished_plan {
            log::info!("Code generation round {}: the page ended without its closing tags; they are added", round + 1);
            drop(loaded_guard);
            if output_language != "edit" {
                remember_engine_words(&file_name_in(continuation_summary), &full_response);
            }
            return Ok(html_closed(&current_content));
        }
        if stalled {
            log::info!(
                "Code generation stopped retrying: round {} added under {} characters",
                round + 1,
                MIN_CONTINUATION_PROGRESS_CHARS
            );
            drop(loaded_guard);
            return Err(
                "The AI stopped making progress on this, so nothing was changed. Try a smaller request, or break it into steps."
                    .to_string(),
            );
        }
        if round + 1 < MAX_GENERATION_ROUNDS {
            next_prompt = code_continuation_prompt(
                model_path,
                continuation_summary,
                final_prompt,
                &current_content,
                output_language,
                thinking_closed,
            );
        }
    }

    drop(loaded_guard);
    Err(
        "The local model could not finish the file after several continuation attempts. No file was changed — try a smaller request."
            .to_string(),
    )
}

fn format_project_plan(
    plan: &[crate::pro_plan::PlannedFile],
    target_file: &str,
    max_chars: usize,
) -> String {
    let mut ordered = plan.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|file| usize::from(file.file_name != target_file));

    let mut lines = Vec::new();
    let mut used = 0usize;
    for file in ordered {
        let brief_chars = if file.file_name == target_file {
            120
        } else {
            48
        };
        let line = format!(
            "- {} ({}) — {}",
            file.file_name,
            file.language,
            head_chars(&file.brief, brief_chars)
        );
        let line_chars = line.chars().count() + 1;
        if used + line_chars > max_chars {
            lines.push(
                "- [... remaining planned paths omitted from this bounded prompt ...]".into(),
            );
            break;
        }
        used += line_chars;
        lines.push(line);
    }
    lines.join("\n")
}

fn project_reference_context(
    files: &[(String, String)],
    current_file: &str,
    max_reference_chars: usize,
    max_per_file_chars: usize,
) -> String {
    let mut sections = Vec::new();
    let mut used = 0usize;
    for (name, content) in files.iter().rev() {
        if name == current_file || used >= max_reference_chars {
            continue;
        }
        let remaining = max_reference_chars
            .saturating_sub(used)
            .min(max_per_file_chars);
        let excerpt = head_chars(content, remaining);
        used += excerpt.chars().count();
        sections.push(format!("FILE: {name}\n{excerpt}"));
    }
    sections.reverse();
    sections.join("\n\n")
}

fn existing_context_priority(name: &str) -> u8 {
    let lower = crate::text_safe::lower(&name);
    let leaf = lower.rsplit('/').next().unwrap_or(&lower);
    if matches!(
        leaf,
        "package.json"
            | "cargo.toml"
            | "pyproject.toml"
            | "requirements.txt"
            | "readme.md"
            | "tsconfig.json"
            | "vite.config.ts"
            | "vite.config.js"
    ) {
        return 0;
    }
    if lower.starts_with("src/")
        && matches!(
            leaf,
            "main.ts"
                | "main.tsx"
                | "main.js"
                | "main.jsx"
                | "app.ts"
                | "app.tsx"
                | "app.js"
                | "app.jsx"
                | "lib.rs"
                | "main.rs"
                | "index.ts"
                | "index.js"
        )
    {
        return 1;
    }
    if lower.starts_with("src/") || lower.starts_with("app/") || lower.starts_with("tests/") {
        return 2;
    }
    3
}

/// A bounded, source-grounded snapshot for planning and cross-file consistency.
/// Secret-bearing dotfiles are excluded by `list_code_project_files`.
fn collect_existing_project_context(
    project_folder: &str,
    existing_files: &[crate::code_project::CodeProjectFileEntry],
) -> Vec<(String, String)> {
    const MAX_TOTAL_CHARS: usize = 6_000;
    const MAX_PER_FILE_CHARS: usize = 1_200;

    let mut candidates = existing_files.iter().collect::<Vec<_>>();
    candidates.sort_by(|left, right| {
        existing_context_priority(&left.name)
            .cmp(&existing_context_priority(&right.name))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });

    let mut context = Vec::new();
    let mut used = 0usize;
    for file in candidates {
        if used >= MAX_TOTAL_CHARS {
            break;
        }
        let Ok(content) = crate::code_project::read_code_project_file(
            project_folder.to_string(),
            file.name.clone(),
        ) else {
            continue;
        };
        let available = MAX_TOTAL_CHARS.saturating_sub(used).min(MAX_PER_FILE_CHARS);
        if available == 0 {
            break;
        }
        let excerpt = if content.chars().count() <= available {
            content
        } else {
            let head_size = available.saturating_mul(3) / 4;
            let tail_size = available.saturating_sub(head_size);
            format!(
                "{}\n[... excerpt shortened ...]\n{}",
                head_chars(&content, head_size),
                tail_chars(&content, tail_size)
            )
        };
        used += excerpt.chars().count();
        context.push((file.name.clone(), excerpt));
    }
    context
}

fn format_project_context(files: &[(String, String)]) -> String {
    files
        .iter()
        .map(|(name, content)| format!("FILE: {name}\n{content}"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Characters of already-written project files a new file's prompt may carry,
/// as (total, per file), taken from the window the resident engine has.
///
/// Everything else in that prompt is roughly 7,500 characters (instructions,
/// the request, the plan), and the file being written has to come back out
/// again, so only what is left over can go to showing the neighbours.
fn reference_context_budget() -> (usize, usize) {
    let window = crate::commands::resident_context_size().unwrap_or(4_096).min(code_window_cap()) as usize;
    let room = (window * 3).saturating_sub(9_000) / 2;
    let total = room.clamp(1_600, if code_window_cap() > 8_192 { 24_000 } else { 6_000 });
    (total, (total / 2).max(800))
}

fn build_project_file_prompt(
    request: &str,
    plan: &[crate::pro_plan::PlannedFile],
    target: &crate::pro_plan::PlannedFile,
    existing_content: Option<&str>,
    completed_files: &[(String, String)],
    existing_project_files: &[(String, String)],
) -> String {
    let updating_existing = existing_content.is_some();
    let request = head_chars(request, if updating_existing { 1_200 } else { 1_800 });
    let plan_text = format_project_plan(
        plan,
        &target.file_name,
        if updating_existing { 1_800 } else { 4_500 },
    );
    // How much of the files ALREADY WRITTEN this file gets to see.
    //
    // It was 1,600 characters in total and 800 per file, whatever engine was
    // running. That is a paragraph: writing ball.js, the model saw the first
    // few lines of game.js and had to guess the rest, so it guessed a `canvas`
    // and a `PADDLE_SPEED` that were never there (2026-09-20). A roomy window
    // can afford to show the real thing; a small one still gets the old amount.
    let (reference_budget, per_file_budget) = reference_context_budget();
    let references = project_reference_context(
        completed_files,
        &target.file_name,
        if updating_existing { reference_budget / 3 } else { reference_budget },
        if updating_existing { per_file_budget / 2 } else { per_file_budget },
    );
    let existing_references = project_reference_context(
        existing_project_files,
        &target.file_name,
        if updating_existing { 300 } else { 700 },
        if updating_existing { 300 } else { 500 },
    );
    let existing_block = existing_content
        .map(|content| {
            format!(
                "\nCURRENT CONTENT OF {}:\n```{}\n{}\n```\n",
                target.file_name, target.language, content
            )
        })
        .unwrap_or_default();
    let references_block = if references.is_empty() {
        String::new()
    } else {
        format!(
            "\nALREADY IMPLEMENTED PROJECT FILES (bounded excerpts; keep imports, names, routes, and contracts consistent):\n{references}\n"
        )
    };
    let existing_references_block = if existing_references.is_empty() {
        String::new()
    } else {
        format!(
            "\nRELEVANT EXISTING PROJECT FILES (bounded excerpts; preserve these real APIs and conventions):\n{existing_references}\n"
        )
    };

    format!(
        "You are implementing one complete file in a larger software project.\n\n\
         OVERALL REQUEST:\n{request}\n\n\
         AUTHORITATIVE PROJECT PLAN:\n{plan_text}\n\n\
         TARGET FILE: {file_name}\n\
         LANGUAGE: {language}\n\
         TARGET RESPONSIBILITY: {brief}\n\
         {existing_block}\
         {existing_references_block}\
         {references_block}\n\
         Rules:\n\
         - Output the COMPLETE final content of TARGET FILE only. No explanation or markdown fences.\n\
         - Make it runnable and production-quality for the requested scope; no TODOs, placeholders, \
           \"implement later\" comments, omitted sections, or fake imports.\n\
         - Use only paths and modules present in the authoritative plan or standard/runtime dependencies \
           declared by this project. Imports, exports, DOM IDs, routes, types, and CSS class names must agree.\n\
         - Preserve useful current content when updating an existing file, but fully implement the request.\n\
         - Keep secrets out of source. Use environment-variable names and an .env.example when configuration is needed.\n\
         - Finish every structure you open and stop only after the entire target file is complete.\n\n\
         Begin {file_name} now:\n",
        file_name = target.file_name,
        language = target.language,
        brief = target.brief,
    )
}

/// Plan and execute a complete multi-file project change. The planner runs for
/// both new and existing projects, then the coding model writes each file with
/// the full plan and bounded excerpts of already-completed files as context.
/// Project-mode failures are terminal and explicitly reported. They never
/// silently fall through to the legacy single-file path, which could otherwise
/// claim success after fulfilling only a fraction of a full-project request.
#[derive(Clone, Debug)]
pub(crate) struct ProjectGenerationResult {
    pub files_changed: Vec<String>,
    pub last_file_name: String,
    pub last_content: String,
    /// Present for channel coding agents, which run the bounded autonomous
    /// verification-and-repair loop after each complete atomic project pass.
    pub verification: Option<ProjectVerificationSummary>,
    /// The files the AI would touch. The whole answer in Plan mode.
    pub plan: Vec<crate::pro_plan::PlannedFile>,
    /// Manual mode: prepared files waiting to be accepted. Nothing was written.
    pub pending_review: Option<crate::code_review::PendingReviewSummary>,
    /// Plan mode: the plan in plain words — what it will be, how it will work,
    /// the steps. None when the engine could not write one.
    pub plan_explanation: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProjectVerificationState {
    Passed,
    Skipped,
    Failed,
    Stopped,
}

#[derive(Clone, Debug)]
pub(crate) struct ProjectVerificationSummary {
    pub state: ProjectVerificationState,
    pub cycles: usize,
    pub repairs: usize,
    pub task: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug)]
pub(crate) enum ProjectProgressEvent {
    Planning,
    PlanReady {
        files: Vec<crate::pro_plan::PlannedFile>,
    },
    FileStarted {
        index: usize,
        total: usize,
        file: crate::pro_plan::PlannedFile,
    },
    Output {
        chunk: String,
    },
    /// Words to the person ("The page reported an error, fixing it"), not code:
    /// shown as chat text above the code being written, never inside it (Hector,
    /// 2026-11-05: in the code box "it just looks like code").
    Note {
        text: String,
    },
    FileFinished {
        index: usize,
        total: usize,
        file: crate::pro_plan::PlannedFile,
        added: usize,
        removed: usize,
    },
    VerificationSkipped {
        reason: String,
    },
    VerificationStarted {
        cycle: usize,
        max_cycles: usize,
        task: String,
        command: String,
    },
    VerificationOutput {
        cycle: usize,
        task: String,
        stream: String,
        chunk: String,
    },
    VerificationFinished {
        cycle: usize,
        task: String,
        success: bool,
        code: Option<i32>,
        stopped: bool,
        timed_out: bool,
        duration_ms: u64,
        message: String,
    },
    RepairStarted {
        attempt: usize,
        max_attempts: usize,
        failed_task: String,
        diagnostic: String,
    },
}

fn is_named_test_file(file_name: &str) -> bool {
    let file_name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name);
    let lower = stem.to_ascii_lowercase();

    // These are commonly implementation helpers rather than executable test
    // files. A test helper inside tests/, spec/, or __tests__/ remains
    // protected by the directory check in `is_protected_repair_path`.
    if matches!(
        lower.as_str(),
        "test_utils" | "test-utils" | "test_helpers" | "test-helpers"
    ) {
        return false;
    }

    if matches!(lower.as_str(), "test" | "tests" | "spec" | "specs")
        || [
            ".test", "_test", "-test", ".tests", "_tests", "-tests", ".spec", "_spec", "-spec",
            ".specs", "_specs", "-specs",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
        || ["test_", "test-", "spec_", "spec-"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
    {
        return true;
    }

    // JUnit/NUnit/PHPUnit-style names are normally CamelCase (UserTest,
    // TestUser). Preserve lowercase words such as "contest" and "latest".
    ["Test", "Tests", "Spec", "Specs"]
        .iter()
        .any(|suffix| stem.ends_with(suffix))
        || ["Test", "Spec"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|remainder| {
                remainder
                    .chars()
                    .next()
                    .is_some_and(|character| character.is_uppercase() || character.is_ascii_digit())
            })
        })
}

fn is_repair_protected_tool_config(segments: &[String]) -> bool {
    let Some(file_name) = segments.last().map(String::as_str) else {
        return false;
    };

    let in_protected_ci_directory = segments
        .windows(2)
        .any(|pair| pair[0] == ".github" && pair[1] == "workflows")
        || segments
            .iter()
            .any(|segment| matches!(segment.as_str(), ".circleci" | ".buildkite" | ".woodpecker"));
    if in_protected_ci_directory {
        return true;
    }

    const EXACT_CONFIGS: &[&str] = &[
        ".coveragerc",
        ".flake8",
        ".flowconfig",
        ".gitlab-ci.yml",
        ".gitlab-ci.yaml",
        ".golangci.json",
        ".golangci.toml",
        ".golangci.yaml",
        ".golangci.yml",
        ".pre-commit-config.yaml",
        ".pre-commit-config.yml",
        ".pylintrc",
        ".rspec",
        ".rubocop.yml",
        ".ruff.toml",
        ".swiftlint.yml",
        ".travis.yml",
        "appveyor.yml",
        "appveyor.yaml",
        "azure-pipelines.yml",
        "azure-pipelines.yaml",
        "biome.json",
        "biome.jsonc",
        "bitbucket-pipelines.yml",
        "bitbucket-pipelines.yaml",
        "clippy.toml",
        "conftest.py",
        "deno.json",
        "deno.jsonc",
        "jenkinsfile",
        "junit-platform.properties",
        "mypy.ini",
        "noxfile.py",
        "phpunit.xml",
        "phpunit.xml.dist",
        "pylintrc",
        "pyrightconfig.json",
        "pytest.ini",
        "ruff.toml",
        "testng.xml",
        "tox.ini",
    ];
    if EXACT_CONFIGS.contains(&file_name) {
        return true;
    }

    const CONFIG_FAMILIES: &[&str] = &[
        ".eslintrc",
        ".mocharc",
        ".prettierrc",
        ".stylelintrc",
        "commitlint.config",
        "cypress.config",
        "eslint.config",
        "jest.config",
        "jsconfig",
        "karma.conf",
        "lint-staged.config",
        "playwright.config",
        "prettier.config",
        "stylelint.config",
        "tsconfig",
        "vitest.config",
    ];
    CONFIG_FAMILIES.iter().any(|family| {
        file_name == *family
            || file_name
                .strip_prefix(family)
                .is_some_and(|suffix| suffix.starts_with('.'))
    })
}

fn is_protected_repair_path(file_name: &str) -> bool {
    let segments = file_name
        .split(['/', '\\'])
        .filter(|segment| !segment.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    if segments.iter().any(|segment| {
        matches!(
            segment.as_str(),
            "test" | "tests" | "__tests__" | "spec" | "specs" | "__snapshots__" | "snapshots"
        )
    }) {
        return true;
    }
    is_named_test_file(file_name) || is_repair_protected_tool_config(&segments)
}

fn validate_repair_plan(plan: &[crate::pro_plan::PlannedFile]) -> Result<(), String> {
    if let Some(protected) = plan
        .iter()
        .find(|planned| is_protected_repair_path(&planned.file_name))
    {
        return Err(format!(
            "Autonomous repair cannot modify the protected test or validation configuration file '{}'. Tests and validation rules remain unchanged; no project files were changed.",
            protected.file_name
        ));
    }
    Ok(())
}

fn package_scripts_value(source: Option<&str>) -> Result<Option<serde_json::Value>, String> {
    let Some(source) = source else {
        return Ok(None);
    };
    let package: serde_json::Value = serde_json::from_str(source).map_err(|error| {
        format!(
            "The existing package.json could not be checked for repair integrity ({error}). No project files were changed."
        )
    })?;
    Ok(package.get("scripts").cloned())
}

fn validate_repair_candidate(
    file_name: &str,
    existing_content: Option<&str>,
    candidate: &str,
) -> Result<(), String> {
    let leaf_name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    if !leaf_name.eq_ignore_ascii_case("package.json") {
        return Ok(());
    }

    let existing_scripts = package_scripts_value(existing_content)?;
    let candidate_package: serde_json::Value =
        serde_json::from_str(candidate).map_err(|error| {
            format!(
                "The repaired package.json is invalid JSON ({error}). No project files were changed."
            )
        })?;
    let candidate_scripts = candidate_package.get("scripts").cloned();
    if candidate_scripts != existing_scripts {
        return Err(
            "Autonomous repair cannot add, remove, or change package.json scripts. Restore the complete existing scripts object and repair implementation or dependency fields instead. No project files were changed."
                .to_string(),
        );
    }
    Ok(())
}

fn validate_planned_candidate(
    candidate: &str,
    language: &str,
    repair_mode: bool,
    file_name: &str,
    existing_content: Option<&str>,
) -> Result<(), String> {
    validate_generated_file(candidate, language)?;
    if repair_mode {
        validate_repair_candidate(file_name, existing_content, candidate)?;
    }
    Ok(())
}

/// Without a package.json nothing turns .tsx, .jsx or .ts into something a
/// browser runs, so on a plain page those files are dead. Mellum planned a
/// calendar as index.html + script.js and four React files beside them, then
/// put "add a habit tracker" into src/App.tsx while the page kept loading
/// script.js: four minutes of writing, nothing on screen changed (robot,
/// 2026-10-26). They leave the plan; what they were for goes to the script
/// the page runs. A package.json in the same plan builds nothing either: the
/// Code tab opens the page from disk. Mellum planned a game as index.html +
/// game.js + package.json + three React files, then loaded Button.tsx with a
/// script tag the browser could never run (robot, 2026-10-27).
fn plan_kept_to_what_the_page_runs(plan: &mut Vec<crate::pro_plan::PlannedFile>, existing_names: &[String], project_folder: &str) {
    let needs_build = |name: &str| {
        let lower = crate::text_safe::lower(&name);
        lower.ends_with(".tsx") || lower.ends_with(".jsx") || (lower.ends_with(".ts") && !lower.ends_with(".d.ts"))
    };
    let is_package = |name: &str| name.rsplit('/').next().unwrap_or(name).eq_ignore_ascii_case("package.json");
    if existing_names.iter().any(|n| is_package(n)) || !plan.iter().any(|p| needs_build(&p.file_name)) {
        return;
    }
    // The script the page on disk loads, else one this plan writes.
    let page = std::fs::read_to_string(std::path::Path::new(project_folder).join("index.html")).unwrap_or_default();
    let loaded = page.split("<script").skip(1).find_map(|tag| {
        let tag = tag.split('>').next()?;
        let src = tag.split("src=").nth(1)?.trim_start_matches(['"', '\'']);
        let src = src.split(['"', '\'']).next()?.trim_start_matches("./");
        existing_names.iter().find(|n| n.eq_ignore_ascii_case(src) && n.to_lowercase().ends_with(".js")).cloned()
    });
    let planned = plan.iter().find(|p| p.file_name.to_lowercase().ends_with(".js")).map(|p| p.file_name.clone());
    let Some(target) = loaded.or(planned) else { return };
    let dropped: Vec<crate::pro_plan::PlannedFile> = plan.iter().filter(|p| needs_build(&p.file_name)).cloned().collect();
    plan.retain(|p| !needs_build(&p.file_name) && !is_package(&p.file_name));
    log::info!(
        "The page runs {target} and nothing builds {}, so they are left out and their part goes to {target}",
        dropped.iter().map(|p| p.file_name.as_str()).collect::<Vec<_>>().join(", ")
    );
    if plan.iter().any(|p| p.file_name == target) {
        return;
    }
    let briefs = dropped.iter().map(|p| p.brief.trim()).filter(|b| !b.is_empty()).collect::<Vec<_>>().join("; ");
    plan.push(crate::pro_plan::PlannedFile {
        file_name: target.clone(),
        language: crate::code_project::language_for(&target),
        brief: format!("Plain JavaScript, no React or build step: {briefs}"),
    });
}

/// A change planned into a script the page never runs changes nothing on
/// screen. E2B's calendar build left a second copy of the app in main.js;
/// "add a habit tracker" was written there, and a repair then loaded main.js
/// too, so two apps ran on one page (robot, 2026-10-27). Such a script leaves
/// the plan and its part goes to a script the page runs.
fn plan_kept_off_scripts_the_page_never_runs(plan: &mut Vec<crate::pro_plan::PlannedFile>, existing_names: &[String], project_folder: &str) {
    let is_script = |name: &str| {
        let lower = crate::text_safe::lower(&name);
        lower.ends_with(".js") || lower.ends_with(".mjs")
    };
    let on_disk = |name: &str| existing_names.iter().any(|n| n.replace('\\', "/").eq_ignore_ascii_case(&name.replace('\\', "/")));
    if !plan.iter().any(|p| is_script(&p.file_name) && on_disk(&p.file_name)) {
        return;
    }
    let files: Vec<(String, String)> = existing_names
        .iter()
        .filter(|n| is_script(n) || n.to_lowercase().ends_with(".html"))
        .filter_map(|n| std::fs::read_to_string(std::path::Path::new(project_folder).join(n)).ok().map(|c| (n.clone(), c)))
        .collect();
    let Some((loaded, reached)) = crate::code_check::scripts_the_pages_run(&files) else { return };
    let key = |name: &str| name.trim().trim_start_matches("./").replace('\\', "/").to_lowercase();
    let dead = |name: &str| is_script(name) && on_disk(name) && !reached.contains(&key(name));
    if !plan.iter().any(|p| dead(&p.file_name)) {
        return;
    }
    // A running script this plan already changes, else the one the page loads.
    let target = plan
        .iter()
        .map(|p| p.file_name.clone())
        .find(|name| is_script(name) && reached.contains(&key(name)))
        .or_else(|| existing_names.iter().find(|n| loaded.first().is_some_and(|first| key(n) == *first)).cloned());
    let Some(target) = target else { return };
    let dropped: Vec<crate::pro_plan::PlannedFile> = plan.iter().filter(|p| dead(&p.file_name)).cloned().collect();
    plan.retain(|p| !dead(&p.file_name));
    log::info!(
        "The page never runs {}, so the change goes to {target}",
        dropped.iter().map(|p| p.file_name.as_str()).collect::<Vec<_>>().join(", ")
    );
    let briefs = dropped.iter().map(|p| p.brief.trim()).filter(|b| !b.is_empty()).collect::<Vec<_>>().join("; ");
    if let Some(slot) = plan.iter_mut().find(|p| p.file_name == target) {
        if !briefs.is_empty() {
            slot.brief = format!("{} {briefs}", slot.brief.trim());
        }
        return;
    }
    plan.push(crate::pro_plan::PlannedFile {
        file_name: target.clone(),
        language: crate::code_project::language_for(&target),
        brief: briefs,
    });
}

/// Past this size a script is changed by splicing edits into it, which is
/// where small engines lose a new feature (see `plan_new_feature_in_its_own_file`).
const FEATURE_FILE_MIN_CHARS: usize = 3_000;

/// "add a habit tracker under the calendar…" -> "habit-tracker.js": the words
/// after the add, up to the first word that says where or how.
/// The words that ask to add something, for both the name and the decision.
const ADD_WORDS: &[&str] = &["add", "anade", "anadir", "anadele", "agrega", "agregar", "agregale", "include", "incluye", "incluir"];

fn feature_file_name(request: &str) -> String {
    let plain = crate::routing::normalize(request);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    const ADD: &[&str] = ADD_WORDS;
    const SKIP: &[&str] = &["a", "an", "the", "some", "un", "una", "el", "la", "los", "las", "unos", "unas", "new", "nuevo", "nueva", "me", "it", "le"];
    const STOP: &[&str] = &[
        "under", "below", "above", "to", "into", "in", "on", "that", "which", "with", "for", "so", "and", "where", "debajo", "bajo",
        "encima", "a", "al", "en", "que", "con", "para", "y", "donde", "de", "del",
    ];
    let start = words.iter().position(|w| ADD.contains(w)).map_or(0, |i| i + 1);
    let name: Vec<&str> = words[start..]
        .iter()
        .skip_while(|w| SKIP.contains(w))
        .take_while(|w| !STOP.contains(w))
        .take(3)
        .copied()
        .collect();
    if name.is_empty() {
        "feature.js".to_string()
    } else {
        format!("{}.js", name.join("-"))
    }
}

/// Whether a change request adds something new, rather than fixing or
/// changing what is there.
fn adds_a_feature(request: &str) -> bool {
    let plain = crate::routing::normalize(request);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    // "the add button doesn't work" reports a bug in what is there: an add
    // followed by a part of the page, or a word that says something fails, is
    // not a new feature (review, 2026-10-29).
    let add_at = words.iter().position(|w| ADD_WORDS.contains(w));
    let names_a_part = add_at.and_then(|i| words.get(i + 1)).is_some_and(|next| {
        ["button", "buttons", "boton", "botones", "task", "tasks", "tarea", "tareas", "section", "seccion", "form", "function", "feature"].contains(next)
    });
    // An order, not a story: "when I add a task the calendar resets" tells
    // what goes wrong (second review, 2026-10-29). The add opens the request
    // or follows a please / can you.
    let ordered = add_at.is_some_and(|i| {
        i == 0
            || [
                "please", "pls", "porfa", "can", "could", "you", "puedes", "podrias", "me", "now", "also", "tambien", "ahora", "and", "y",
                "then", "luego", "to", "want", "quiero", "like",
            ]
            .contains(&words[i - 1])
    });
    ordered
        && !names_a_part
        && !has(&[
            "fix", "arregla", "arreglar", "bug", "broken", "roto", "error", "remove", "quita", "elimina", "delete", "borra", "borrar",
            "work", "works", "working", "funciona", "doesn", "didn", "isn", "nothing", "nada", "not", "no", "wrong", "mal",
        ])
}

/// The top-level names a plain script defines, which a script loaded after it
/// can use: `function render(`, `const state`, `let tasks`, `class Calendar`.
fn top_level_names(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in source.lines().filter(|l| !l.starts_with(char::is_whitespace)) {
        let rest = line
            .strip_prefix("async function ")
            .or_else(|| line.strip_prefix("function "))
            .or_else(|| line.strip_prefix("const "))
            .or_else(|| line.strip_prefix("let "))
            .or_else(|| line.strip_prefix("var "))
            .or_else(|| line.strip_prefix("class "));
        let Some(rest) = rest else { continue };
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// A feature added to a page whose plain script is already long goes into a
/// script of its own, written whole, instead of edits spliced into the long
/// one. Small engines lost "add a habit tracker" that way on every engine:
/// edits quoting lines the window never showed them, lines that appear three
/// times, a listener added and the table entry it needs missed; Mellum spent
/// 25 minutes and added nothing (robot, 2026-10-28/29). The new script runs
/// after the old one, so it can use the old one's names; the page is changed
/// only for the feature's elements, and code loads the new script
/// (`feature_script_loaded`). Plain scripts only: a module would not see the
/// old script's names. Returns (new script, the script it follows).
fn plan_new_feature_in_its_own_file(
    plan: &mut Vec<crate::pro_plan::PlannedFile>,
    request: &str,
    project_folder: &str,
) -> Option<(String, String)> {
    if !adds_a_feature(request) {
        return None;
    }
    let page_name = "index.html";
    let page = std::fs::read_to_string(std::path::Path::new(project_folder).join(page_name)).ok()?;
    // The one plain script the page runs, and it is long.
    let scripts: Vec<&str> = page.split("<script").skip(1).filter_map(|tag| tag.split('>').next()).collect();
    // A page that runs its scripts as modules shares no names with a new script,
    // so there the feature is written to stand on its own. E2B's calendar
    // (modules) got "add a habit tracker" as edits spread over calendar.js and
    // app.js: an "Add Habit" button in every day cell and none of them working
    // (robot, 2026-11-05).
    let module_page = scripts.iter().any(|tag| tag.contains("module"));
    let sources: Vec<String> = scripts
        .iter()
        .filter_map(|tag| tag.split("src=").nth(1))
        .filter_map(|src| src.trim_start_matches(['"', '\'']).split(['"', '\'']).next().map(|s| s.trim_start_matches("./").to_string()))
        .filter(|src| !src.contains("://"))
        .collect();
    // One plain script; on a module page, the first script the plan wants changed
    // (Qwen's calendar ran app.js, utils.js and data.js as modules).
    let script: &String = if module_page {
        sources.iter().find(|src| plan.iter().any(|p| p.file_name.replace('\\', "/").eq_ignore_ascii_case(src)))?
    } else {
        let [one] = sources.as_slice() else { return None };
        one
    };
    let existing = std::fs::read_to_string(std::path::Path::new(project_folder).join(script)).ok()?;
    if !module_page && existing.len() < FEATURE_FILE_MIN_CHARS {
        return None;
    }
    // The plan has to want that script changed for the feature.
    let index = plan.iter().position(|p| p.file_name.replace('\\', "/").eq_ignore_ascii_case(script))?;
    let mut new_name = feature_file_name(request);
    if let Some(dir) = script.rsplit_once('/').map(|(dir, _)| dir) {
        new_name = format!("{dir}/{new_name}");
    }
    if std::path::Path::new(project_folder).join(&new_name).exists() {
        return None;
    }
    // The planner already chose a new script of its own for the feature: two
    // would implement it twice (second review, 2026-10-29).
    let is_script = |name: &str| name.to_lowercase().ends_with(".js");
    if plan.iter().any(|p| is_script(&p.file_name) && !std::path::Path::new(project_folder).join(&p.file_name).exists()) {
        return None;
    }
    let old = plan.remove(index);
    // On a module page every change the plan wanted in the scripts already there
    // is the feature's: it all goes into the new one.
    let mut folded = vec![old.brief.trim().to_string()];
    if module_page {
        let on_disk = |name: &str| std::path::Path::new(project_folder).join(name).exists();
        folded.extend(plan.iter().filter(|p| is_script(&p.file_name) && on_disk(&p.file_name)).map(|p| p.brief.trim().to_string()));
        plan.retain(|p| !(is_script(&p.file_name) && on_disk(&p.file_name)));
    }
    let names = top_level_names(&existing);
    let shown: Vec<&str> = names.iter().map(String::as_str).take(16).collect();
    plan.retain(|p| !p.file_name.eq_ignore_ascii_case(&new_name));
    let page_at = plan.iter().position(|p| p.file_name.eq_ignore_ascii_case(page_name));
    // The feature's own elements, named from the request: given only "add the
    // feature's elements", E2B's page got an empty "Habit Tracker" box, and the
    // habit script took the calendar's own "Add Task" button and box (robot,
    // 2026-11-05).
    let own = buttons_asked(request).into_iter().next().map(|(verb, thing)| {
        let title = |w: &str| w.chars().next().map(|c| c.to_ascii_uppercase().to_string() + &w[1..]).unwrap_or_default();
        (format!("{thing}Input"), format!("{verb}{}Btn", title(&thing)), format!("{thing}List"))
    });
    let page_brief = match &own {
        Some((input, button, list)) => format!(
            "Add only the new feature's elements, where the request says: a text box with id {input}, a button with id {button} and a list with id {list}; keep everything else as it is."
        ),
        None => "Add only the new feature's elements (each with an id), where the request says; keep everything else as it is.".to_string(),
    };
    let own_line = own
        .as_ref()
        .map(|(input, button, list)| format!(" Use only its own elements #{input}, #{button} and #{list}, never the page's other boxes or buttons, and do not create them again."))
        .unwrap_or_default();
    match page_at {
        Some(at) => plan[at].brief = format!("{} {page_brief}", plan[at].brief.trim()),
        None => plan.insert(0, crate::pro_plan::PlannedFile { file_name: page_name.to_string(), language: "html".to_string(), brief: page_brief.to_string() }),
    }
    let page_at = plan.iter().position(|p| p.file_name.eq_ignore_ascii_case(page_name)).unwrap_or(0);
    plan.insert(
        page_at + 1,
        crate::pro_plan::PlannedFile {
            file_name: new_name.clone(),
            language: "javascript".to_string(),
            brief: if module_page {
                format!(
                    "A new plain script (no import/export) with ALL the code for the new feature, standing on its own: {}. It uses nothing from the other scripts. Find the feature's elements by the ids in index.html, connect every button, show what is added, and save to localStorage if the feature keeps data.{own_line}",
                    folded.join("; "),
                )
            } else {
                format!(
                    "A new plain script (no import/export) with ALL the code for the new feature: {}. The page runs {script} first, which already defines {}; use those names, never define them again. Find the feature's elements by the ids in index.html, connect every button, and save to localStorage if the feature keeps data.{own_line}",
                    folded.join("; "),
                    if shown.is_empty() { "nothing you need".to_string() } else { shown.join(", ") },
                )
            },
        },
    );
    log::info!("The new feature goes into {new_name} instead of edits to {script} ({} chars)", existing.len());
    Some((new_name, script.clone()))
}

/// The page loads the feature script, right after the script it follows.
/// Code, not the engine: the tag is one line and must not be forgotten.
fn feature_script_loaded(page: &str, new_script: &str, after: &str) -> Option<String> {
    // The exact script, not a name inside another: a page loading a CDN's
    // chart.js already "contained" a new chart.js (review, 2026-10-29).
    let loaded = [("\"", ""), ("'", ""), ("\"", "./"), ("'", "./")]
        .iter()
        .any(|(q, dot)| page.contains(&format!("src={q}{dot}{new_script}{q}")));
    if loaded {
        return None;
    }
    let tag_at = ["\"", "'"]
        .iter()
        .flat_map(|q| [format!("src={q}{after}{q}"), format!("src={q}./{after}{q}")])
        .find_map(|pattern| page.find(&pattern))?;
    let close = page[tag_at..].find("</script>").map(|i| tag_at + i + "</script>".len())?;
    let line_start = page[..tag_at].rfind('\n').map_or(0, |i| i + 1);
    let indent: String = page[line_start..].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    // Deferred: it runs after the page is built and after the script it
    // follows, deferred or not; GreenCube itself writes app.js deferred, and a
    // plain tag ran before it (second review, 2026-10-29).
    Some(format!("{}\n{indent}<script src=\"{new_script}\" defer></script>{}", &page[..close], &page[close..]))
}

fn run_planned_project(
    app: &AppHandle,
    loaded_state: &Arc<std::sync::Mutex<Option<crate::commands::LoadedState>>>,
    stop_flag: &Arc<std::sync::atomic::AtomicBool>,
    prompt: &str,
    project_folder: &str,
    existing_files: &[crate::code_project::CodeProjectFileEntry],
    planning_model_path: &str,
    coding_model_path: &str,
    repair_mode: bool,
    emit_events: bool,
    build_mode: crate::code_review::BuildMode,
    observer: Option<&dyn Fn(ProjectProgressEvent)>,
) -> Result<ProjectGenerationResult, String> {
    // Words from an earlier build must not turn up under this one.
    let _ = take_engine_notes();
    if emit_events {
        reset_generation_progress("planning");
    }
    if let Some(observer) = observer {
        observer(ProjectProgressEvent::Planning);
    }
    if !repair_mode && build_mode != crate::code_review::BuildMode::Plan {
        if let Some(result) = site_changed_by_code(prompt, project_folder, build_mode) {
            return result;
        }
        let job = if existing_files.is_empty() && crate::site_kit::asks_for_a_website(prompt) {
            Some(None)
        } else {
            site_form_to_change(prompt, project_folder).map(Some)
        };
        if let Some(job) = job {
            match site_from_form(app, loaded_state, stop_flag, prompt, job, project_folder, coding_model_path, build_mode) {
                Ok(result) => return Ok(result),
                Err(reason) => log::info!("The website form did not work ({reason}); going file by file"),
            }
        }
    }
    let existing_names = existing_files
        .iter()
        .map(|file| file.name.clone())
        .collect::<Vec<_>>();
    let existing_project_context = collect_existing_project_context(project_folder, existing_files);
    // What this machine will sit through, overridable in Settings.
    let file_cap = crate::commands::current_planned_file_cap();
    let plan_prompt = crate::pro_plan::build_plan_prompt(
        prompt,
        &existing_names,
        &format_project_context(&existing_project_context),
        file_cap,
    );
    let raw_plan = match run_one_file_generation(
        app,
        loaded_state,
        stop_flag,
        planning_model_path,
        &plan_prompt,
        "project-plan",
        "Finish the project plan. Output only relative/path.ext | implementation brief lines, then PROJECT_PLAN_COMPLETE.",
        emit_events,
        observer,
    ) {
        Ok(plan) => plan,
        Err(error) => return Err(error),
    };
    if stop_flag.load(Ordering::Relaxed) {
        return Err(
            "Project generation stopped before planning finished. No files were changed."
                .to_string(),
        );
    }
    if !crate::pro_plan::plan_has_end_marker(&raw_plan) {
        return Err(
            "The local model stopped before confirming the project plan was complete. No files were changed."
                .to_string(),
        );
    }

    let mut plan = crate::pro_plan::parse_plan(&raw_plan);
    // A new small web app: one script and one style sheet, as the planner was asked.
    if existing_files.is_empty() {
        let merged = crate::pro_plan::small_app_files_merged(&mut plan, prompt);
        if !merged.is_empty() {
            log::info!("plan: {} folded into one file each for scripts and styles", merged.join(", "));
        }
    }
    // The planner is asked for at most `file_cap` files and told to put the
    // important ones first, but it is a small model and it overruns. Cutting the
    // tail beats an hour of watching: what is left is the core of the request,
    // and the caller is told so it can offer to carry on.
    let planned_before_cap = plan.len();
    let trimmed_from = if planned_before_cap > file_cap {
        plan.truncate(file_cap);
        Some(planned_before_cap)
    } else {
        None
    };
    if plan.is_empty() {
        return Err(
            "The local model did not return a usable project plan. No files were changed — try rephrasing the request."
                .to_string(),
        );
    }
    for planned in &mut plan {
        if let Some(existing) = existing_files
            .iter()
            .find(|existing| existing.name.eq_ignore_ascii_case(&planned.file_name))
        {
            planned.file_name = existing.name.clone();
            planned.language = existing.language.clone();
        }
    }
    if repair_mode {
        validate_repair_plan(&plan)?;
    }
    plan_kept_to_what_the_page_runs(&mut plan, &existing_names, project_folder);
    plan_kept_off_scripts_the_page_never_runs(&mut plan, &existing_names, project_folder);
    let feature_file = if repair_mode { None } else { plan_new_feature_in_its_own_file(&mut plan, prompt, project_folder) };
    // How much of a long file we can SHOW the model when it changes one.
    // Nothing is refused for being too long any more: a file past
    // EDIT_IN_PLACE_MIN_CHARS is changed line by line instead of written out
    // again, so a project can grow as large as the person's project really is.
    let rewrite_budget = project_rewrite_budget_chars(loaded_state);
    if emit_events {
        set_generation_plan(&plan);
    }
    if let Some(observer) = observer {
        observer(ProjectProgressEvent::PlanReady {
            files: plan.clone(),
        });
    }

    // Say it out loud rather than quietly building less than was asked for.
    if trimmed_from.is_some() {
        let note = format!(
            "That is a big one for this computer, so I am building the {} most important files first. Ask me to carry on afterwards and I will add the rest.\n\n",
            plan.len()
        );
        if let Some(observer) = observer {
            observer(ProjectProgressEvent::Note {
                text: note.clone(),
            });
        }
        if emit_events {
            app.emit("code-gen-note", note.trim()).ok();
        }
    }

    if emit_events {
        app.emit(
            "code-gen-plan",
            CodeGenPlanEvent {
                files: plan
                    .iter()
                    .map(|file| PlannedFileInfo {
                        file_name: file.file_name.clone(),
                        language: file.language.clone(),
                        brief: file.brief.clone(),
                    })
                    .collect(),
                trimmed_from,
            },
        )
        .ok();
    }

    if build_mode == crate::code_review::BuildMode::Plan {
        let plan_explanation = explain_plan(loaded_state, planning_model_path, prompt, &plan);
        return Ok(ProjectGenerationResult {
            files_changed: Vec::new(),
            last_file_name: String::new(),
            last_content: String::new(),
            verification: None,
            plan,
            pending_review: None,
            plan_explanation,
        });
    }

    let total = plan.len();
    let mut completed_content: Vec<(String, String)> = Vec::new();
    let mut expected_originals: Vec<(String, Option<String>)> = Vec::new();
    let mut changed_files = Vec::new();

    for (index, planned) in plan.iter().enumerate() {
        // Checked at the top of every step, not just once — Stop cancels the
        // WHOLE remaining plan, not just whichever step happened to be
        // running when it was clicked.
        if stop_flag.load(Ordering::Relaxed) {
            return Err(format!(
                "Project generation stopped after preparing {} of {} files. No project files were changed.",
                changed_files.len(),
                total
            ));
        }
        if emit_events {
            set_generation_step(Some(&planned.file_name), index);
        }
        if let Some(observer) = observer {
            observer(ProjectProgressEvent::FileStarted {
                index,
                total,
                file: planned.clone(),
            });
        }

        if emit_events {
            app.emit(
                "code-gen-step-start",
                CodeGenStepEvent {
                    index,
                    total,
                    file_name: planned.file_name.clone(),
                    brief: planned.brief.clone(),
                    // Not known until the file has been written.
                    added: 0,
                    removed: 0,
                },
            )
            .ok();
        }

        let existing_content = match crate::code_project::read_existing_code_project_file(
            project_folder,
            &planned.file_name,
        ) {
            Ok(content) => content,
            Err(error) => return Err(error),
        };
        // A file worth more than a couple of pages is CHANGED, not written out
        // again: the model writes only the lines that differ and GreenCube
        // splices them in. There is no size at which that stops working, which
        // is why the "too large to rewrite" wall is gone.
        let edit_in_place = existing_content
            .as_ref()
            .is_some_and(|content| content.len() > EDIT_IN_PLACE_MIN_CHARS);
        expected_originals.push((planned.file_name.clone(), existing_content.clone()));
        if edit_in_place {
            let current = existing_content.clone().unwrap_or_default();
            match edit_one_file(
                app,
                loaded_state,
                stop_flag,
                prompt,
                coding_model_path,
                &plan,
                planned,
                &current,
                &completed_content,
                &existing_project_context,
                rewrite_budget,
                emit_events,
                observer,
            ) {
                // Code for another file is no change to this one: kept as it was.
                Ok(updated) if crate::code_check::css_holding_script(&planned.file_name, &updated) => {
                    log::info!("edit-in-place for {} wrote a script into a style sheet: kept as it was", planned.file_name);
                    expected_originals.pop();
                    continue;
                }
                Ok(updated) => {
                    let (added, removed) = line_change_counts(Some(&current), &updated);
                    completed_content.push((planned.file_name.clone(), updated));
                    changed_files.push(planned.file_name.clone());
                    if let Some(observer) = observer {
                        observer(ProjectProgressEvent::FileFinished {
                            index,
                            total,
                            file: planned.clone(),
                            added,
                            removed,
                        });
                    }
                    if emit_events {
                        set_generation_step(Some(&planned.file_name), index + 1);
                        if index + 1 != total {
                            app.emit(
                                "code-gen-step-done",
                                CodeGenStepEvent {
                                    index,
                                    total,
                                    file_name: planned.file_name.clone(),
                                    brief: planned.brief.clone(),
                                    added,
                                    removed,
                                },
                            )
                            .ok();
                        }
                    }
                    continue;
                }
                // One part of a change that fails keeps the WHOLE change out: B01's page took
                // its half of a change whose script half failed, and the app's only button
                // died (robot, 16 Nov). Nothing is written until the end, so returning here
                // leaves every file as it was (Hector, 16 Nov: "keep none of it"). Not when
                // the engine only wrote no change for it: that file may need none.
                // A style sheet's part only: the rest still runs, unstyled. B01's CSV export was
                // dropped whole because its button's CSS came back with a stray brace (robot,
                // 17 Nov); that part is left as it was below and the rest goes in.
                Err(error) if total > 1 && error != NO_CHANGE_WRITTEN && error != "stopped" && !is_style_sheet(&planned.file_name) => {
                    log::info!("edit-in-place failed for {}: {error}; the whole change is kept out", planned.file_name);
                    return Err(format!(
                        "Nothing was changed: the part of this change for {} did not work, and half a change would break the app, so every file was kept as it was. Try asking again, or ask for that part on its own.",
                        planned.file_name
                    ));
                }
                Err(error) => {
                    // Keep the file exactly as it was and say so, rather than
                    // writing half a change into somebody's project.
                    // To the person, one plain line; what did not match is for the log. The
                    // engine's own instructions ("these lines are not in the file...") were shown
                    // in the chat (Hector's screen, 16 Nov).
                    let note = format!("{} was left as it was: that change did not fit the file.\n\n", planned.file_name);
                    log::info!("edit-in-place failed for {}: {error}", planned.file_name);
                    if let Some(observer) = observer {
                        observer(ProjectProgressEvent::Note { text: note.clone() });
                    }
                    if emit_events {
                        app.emit("code-gen-note", note.trim()).ok();
                    }
                    expected_originals.pop();
                    continue;
                }
            }
        }
        let mut final_prompt = build_project_file_prompt(
            prompt,
            &plan,
            planned,
            existing_content.as_deref(),
            &completed_content,
            &existing_project_context,
        );

        let content = {
            const MAX_VALIDATION_ATTEMPTS: usize = 3;
            let mut accepted = None;
            for attempt in 0..MAX_VALIDATION_ATTEMPTS {
                let candidate = match run_one_file_generation(
                    app,
                    loaded_state,
                    stop_flag,
                    coding_model_path,
                    &final_prompt,
                    &planned.language,
                    &format!(
                        "Finish the complete target file {} ({}) for: {}",
                        planned.file_name, planned.language, planned.brief
                    ),
                    emit_events,
                    observer,
                ) {
                    Ok(content) => content,
                    Err(error) => return Err(error),
                };
                let validation = validate_planned_candidate(
                    &candidate,
                    &planned.language,
                    repair_mode,
                    &planned.file_name,
                    existing_content.as_deref(),
                );
                // A copy of a file already written: Cube 2B wrote taskManager.js as
                // calendar.js again, the same 3,452 characters two days running, so
                // nothing exported TaskManager and every button was dead (robot, 13-14 Nov).
                let copy_of = (attempt + 1 < MAX_VALIDATION_ATTEMPTS && (planned.language.to_lowercase().contains("javascript") || planned.file_name.ends_with(".js")))
                    .then(|| completed_content.iter().find(|(other, text)| *other != planned.file_name && mostly_same_lines(&candidate, text)).map(|(other, _)| other.clone()))
                    .flatten();
                let validation = match (validation, copy_of) {
                    (Ok(()), Some(other)) => {
                        let wanted = names_imported_from(&completed_content, &planned.file_name);
                        let must = if wanted.is_empty() { String::new() } else { format!(" Other files import {} from it, so it must define and export {}.", wanted.join(", "), if wanted.len() == 1 { "it" } else { "them" }) };
                        Err(format!("it repeats {other} instead of being {} itself.{must}", planned.file_name))
                    }
                    (validation, _) => validation,
                };
                let validation = match validation {
                    Ok(()) if crate::code_check::css_holding_script(&planned.file_name, &candidate) => {
                        Err(format!("it is a script, but {} must hold only CSS rules: the script belongs in the .js file.", planned.file_name))
                    }
                    other => other,
                };
                match validation {
                    Ok(()) => {
                        accepted = Some(candidate);
                        break;
                    }
                    Err(error) if attempt + 1 < MAX_VALIDATION_ATTEMPTS => {
                        let rejected = head_chars(&candidate, 5_000);
                        final_prompt = format!(
                            "{final_prompt}\n\n\
                             The previous attempt was rejected by validation: {error}\n\
                             Rewrite the complete target file and correct that problem.\n\
                             PREVIOUS REJECTED OUTPUT:\n{rejected}\n"
                        );
                    }
                    Err(error) => return Err(error),
                }
            }
            accepted.expect("validation loop always accepts or returns")
        };

        let (added, removed) = line_change_counts(existing_content.as_deref(), &content);
        completed_content.push((planned.file_name.clone(), content.clone()));
        changed_files.push(planned.file_name.clone());
        if let Some(observer) = observer {
            observer(ProjectProgressEvent::FileFinished {
                index,
                total,
                file: planned.clone(),
                added,
                removed,
            });
        }
        if emit_events {
            set_generation_step(Some(&planned.file_name), index + 1);
        }

        let is_last = index + 1 == total;
        if emit_events && !is_last {
            app.emit(
                "code-gen-step-done",
                CodeGenStepEvent {
                    index,
                    total,
                    file_name: planned.file_name.clone(),
                    brief: planned.brief.clone(),
                    added,
                    removed,
                },
            )
            .ok();
        }
    }

    // Does it hold together? A small model writes one file at a time and the
    // parts stop matching: a Pong build (2026-09-20) came back as five tidy
    // files where two used a canvas and a speed that no file defined, and the
    // page loaded its modules as plain scripts, so nothing ran at all. Nothing
    // noticed, because there is no build step in a static page and the Docker
    // checks almost nobody has would not have run one anyway.
    if let Some((new_script, after)) = &feature_file {
        if completed_content.iter().any(|(name, _)| name.eq_ignore_ascii_case(new_script)) {
            let page_name = "index.html";
            if let Some((_, page)) = completed_content.iter_mut().find(|(name, _)| name.eq_ignore_ascii_case(page_name)) {
                if let Some(next) = feature_script_loaded(page, new_script, after) {
                    *page = next;
                    log::info!("{page_name}: loads {new_script} after {after}");
                }
            } else if let Ok(Some(page)) = crate::code_project::read_existing_code_project_file(project_folder, page_name) {
                if let Some(next) = feature_script_loaded(&page, new_script, after) {
                    log::info!("{page_name}: loads {new_script} after {after}");
                    expected_originals.push((page_name.to_string(), Some(page)));
                    changed_files.push(page_name.to_string());
                    completed_content.push((page_name.to_string(), next));
                }
            }
        }
    }
    for script in crate::code_check::without_self_imports(&mut completed_content) {
        log::info!("{script}: dropped a line where it imported from itself");
    }
    for script in crate::code_check::without_stray_script_tags(&mut completed_content) {
        log::info!("{script}: dropped a <script> tag line the browser stopped at");
    }
    {
        let rest: Vec<(String, String)> = project_view(project_folder, &completed_content)
            .into_iter()
            .filter(|(name, _)| !completed_content.iter().any(|(written, _)| written == name))
            .collect();
        for pointed in crate::code_check::missing_script_pointed_at_the_unloaded_one(&mut completed_content, &rest) {
            log::info!("{pointed}");
        }
    }
    for taken in crate::code_check::stray_brackets_removed(&mut completed_content) {
        log::info!("{taken}");
    }
    let second_ways_in = crate::code_check::second_entry_points(&completed_content);
    if !second_ways_in.is_empty() {
        log::info!("{} only start the app a second way, from what the page already runs: left out", second_ways_in.join(", "));
        completed_content.retain(|(name, _)| !second_ways_in.contains(name));
    }
    for page in crate::code_check::plain_scripts_where_modules_are_not_needed(&mut completed_content) {
        log::info!("{page}: its own script is loaded as a plain script, so the page also runs opened from disk");
    }
    for given in crate::code_check::ids_given_to_their_boxes(&mut completed_content) {
        log::info!("{given}");
    }
    for renamed in crate::code_check::lookups_given_the_page_ids(&mut completed_content) {
        log::info!("{renamed}");
    }
    // Beside the files this change leaves alone: they share the page's names.
    let untouched: Vec<(String, String)> = project_view(project_folder, &completed_content)
        .into_iter()
        .filter(|(name, _)| !completed_content.iter().any(|(written, _)| written == name))
        .collect();
    for declared in crate::code_check::undeclared_element_names_declared_beside(&mut completed_content, &untouched) {
        log::info!("{declared}");
    }
    // A box a script fills that the page never got: read against the whole
    // project (a change writes only some files), given in the page.
    let mut view = project_view(project_folder, &completed_content);
    for given in crate::code_check::boxes_a_script_fills_given_to_the_page(&mut view) {
        log::info!("{given}");
        let page_name = given.split(':').next().unwrap_or("").to_string();
        let Some((_, page)) = view.iter().find(|(name, _)| *name == page_name) else { continue };
        if let Some((_, written)) = completed_content.iter_mut().find(|(name, _)| *name == page_name) {
            *written = page.clone();
        } else if let Ok(Some(original)) = crate::code_project::read_existing_code_project_file(project_folder, &page_name) {
            expected_originals.push((page_name.clone(), Some(original)));
            changed_files.push(page_name.clone());
            completed_content.push((page_name, page.clone()));
        }
    }
    for swapped in crate::code_check::id_packages_swapped_for_the_browser(&mut completed_content) {
        log::info!("{swapped}");
    }
    for completed in crate::code_check::element_tables_completed(&mut completed_content) {
        log::info!("{completed}");
    }
    for optional in crate::code_check::calls_to_missing_methods_made_optional(&mut completed_content) {
        log::info!("{optional}");
    }
    for dropped in crate::code_check::imports_of_names_defined_here_removed(&mut completed_content) {
        log::info!("{dropped}");
    }
    for linked in crate::code_check::shared_lists_linked(&mut completed_content) {
        log::info!("{linked}");
    }
    // A file a script imports that nobody wrote is written now, from what the
    // script takes from it and how it uses it (code_check::missing_modules):
    // one missing import stops every script on the page.
    for missing in crate::code_check::missing_modules(&project_view(project_folder, &completed_content), 2) {
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }
        let planned = crate::pro_plan::PlannedFile {
            file_name: missing.path.clone(),
            language: "javascript".to_string(),
            brief: format!(
                "A small module that exports {names} (export class / export function / export const) for {importer}, which imports them with `import {{ {names} }}` and uses them like this:\n{uses}",
                names = missing.names.join(", "),
                importer = missing.importer,
                uses = missing.uses.join("\n"),
            ),
        };
        let file_prompt = build_project_file_prompt(prompt, &plan, &planned, None, &completed_content, &existing_project_context);
        let written = run_one_file_generation(
            app,
            loaded_state,
            stop_flag,
            coding_model_path,
            &file_prompt,
            "javascript",
            &format!("Finish the complete target file {} (javascript) for: {}", planned.file_name, planned.brief),
            emit_events,
            observer,
        );
        // `export class TaskManager` was thrown away as "did not export TaskManager", and a
        // class defined without `export` is exported here rather than lost (robot, Cube 2B
        // calendar, 14 Nov: the page never loaded).
        let written = written.map(|content| with_names_exported(&content, &missing.names).unwrap_or(content));
        match written {
            Ok(content) if validate_generated_file(&content, "javascript").is_ok() && with_names_exported(&content, &missing.names).as_deref() == Some(content.as_str()) => {
                // Every written file needs what it was before (here, nothing),
                // or the safe write refuses the whole build: "stopped safely
                // without a partial project write" (robot, v66, 2026-10-29).
                // Only a file that is really absent: one that cannot be read
                // (an odd path, a folder) is left alone, or the safe write
                // would refuse the whole build (review, 2026-10-29).
                match crate::code_project::read_existing_code_project_file(project_folder, &planned.file_name) {
                    Ok(None) => {}
                    Ok(Some(_)) | Err(_) => continue,
                }
                log::info!("{}: written, it was imported by {} and missing", planned.file_name, missing.importer);
                expected_originals.push((planned.file_name.clone(), None));
                changed_files.push(planned.file_name.clone());
                completed_content.push((planned.file_name, content));
            }
            Ok(_) => log::info!("{}: the engine's version did not export {}; left to the repair", planned.file_name, missing.names.join(", ")),
            Err(error) => log::info!("{}: could not be written ({error})", planned.file_name),
        }
    }
    // The whole project as it will be, not only the files this run wrote: a
    // change that left index.html alone was never checked at all (the check
    // needs a page), so "add a habit tracker" could drop methods app.js still
    // called, or go into files the page never loads (2026-10-26). Only what
    // this run wrote can be repaired, so only its problems go to the repair.
    let written: HashSet<String> = completed_content.iter().map(|(name, _)| name.replace('\\', "/")).collect();
    let problems: Vec<crate::code_check::ProjectProblem> =
        crate::code_check::check_web_project(&project_view(project_folder, &completed_content))
            .into_iter()
            .filter(|problem| written.contains(&problem.file_name.replace('\\', "/")))
            // Told to the person, not handed to the engine: asked to make
            // renderCalendar take the year and month, Mellum wrote code that
            // used prevYear where nothing defined it, and a calendar whose
            // arrows did nothing became a page that did nothing (2026-10-26).
            .filter(|problem| !problem.message.contains("takes no values"))
            .collect();
    if !problems.is_empty() {
        log::info!(
            "Project check found {} problem(s): {}",
            problems.len(),
            problems
                .iter()
                .map(|problem| problem.message.as_str())
                .collect::<Vec<_>>()
                .join(" | ")
        );
        let note = "Checking the pieces fit together…\n\n".to_string();
        if let Some(observer) = observer {
            observer(ProjectProgressEvent::Note { text: note.clone() });
        }
        if emit_events {
            app.emit("code-gen-note", note.trim()).ok();
        }
        repair_project_problems(
            app,
            loaded_state,
            stop_flag,
            prompt,
            coding_model_path,
            &plan,
            &problems,
            &mut completed_content,
            &existing_project_context,
            emit_events,
            observer,
        );
        // Whatever is still wrong, say it. A build that quietly hands over
        // something that cannot run is how a person ends up clicking a dead
        // start button and wondering what they did wrong.
        let remaining = crate::code_check::check_web_project(&project_view(project_folder, &completed_content));
        if !remaining.is_empty() {
            // Said plainly: the checks' own wording is written for the engine ("...Use those."),
            // and it was shown in the chat as it was (Hector's screen, 16 Nov). The details are in
            // the log above.
            let mut files: Vec<&str> = remaining.iter().filter_map(|p| p.message.split_whitespace().next()).collect();
            files.sort_unstable();
            files.dedup();
            let note = format!(
                "The files are saved, but {} {} in {} still {} not fit together, so some buttons may not work yet. Tell me what you see when you open it and I will fix it.\n\n",
                remaining.len(),
                if remaining.len() == 1 { "part" } else { "parts" },
                files.join(", "),
                if remaining.len() == 1 { "does" } else { "do" },
            );
            if let Some(observer) = observer {
                observer(ProjectProgressEvent::Note { text: note.clone() });
            }
            if emit_events {
                app.emit("code-gen-note", note.trim()).ok();
            }
        }
    }

    restore_dropped_definitions(project_folder, &expected_originals, &mut completed_content);
    let folder = std::path::Path::new(project_folder);
    // Again here: files written since the first pass have the same faults.
    for script in crate::code_check::without_self_imports(&mut completed_content) {
        log::info!("{script}: dropped a line where it imported from itself");
    }
    for page in crate::code_check::page_loads_put_right(&mut completed_content, |path| folder.join(path).exists()) {
        log::info!("{page}: a script or style it loads was put right");
    }
    for script in crate::code_check::month_steps_kept_safe(&mut completed_content) {
        log::info!("{script}: a month step made safe for the 31st");
    }
    let filled = missing_pictures_filled(&mut completed_content, |path| folder.join(path).exists());
    if filled > 0 {
        log::info!("{filled} picture(s) the page names do not exist: a grey stand-in takes their place");
        for (name, _) in &completed_content {
            if !expected_originals.iter().any(|(known, _)| known == name) {
                expected_originals.push((name.clone(), None));
            }
        }
    }

    let pending_review = if build_mode == crate::code_review::BuildMode::Manual {
        Some(crate::code_review::stage(
            project_folder,
            &completed_content,
            &expected_originals,
        )?)
    } else {
        crate::code_project::write_code_project_files_transactional_checked(
            project_folder,
            &completed_content,
            &expected_originals,
        )?;
        // The files are on disk, so the page can be OPENED. Reading a project
        // catches a name nothing defines; only running it catches a button
        // wired to a function that throws, which is what "I clicked start and
        // nothing happened" actually was.
        //
        // Auto mode fixes what the page reports, once, by itself. It used to
        // stop at "Tell me to fix that and I will", which a person in Auto mode
        // has explicitly asked not to have to say (Hector, 2026-09-27).
        let mut errors = runtime_errors_of(app, project_folder, &completed_content);
        errors.extend(asked_buttons_missing(prompt, &project_view(project_folder, &completed_content)));
        if !errors.is_empty()
            && build_mode == crate::code_review::BuildMode::Auto
            && !stop_flag.load(Ordering::Relaxed)
        {
            let note = "The page reported an error when I opened it — fixing it…\n\n".to_string();
            if let Some(observer) = observer {
                observer(ProjectProgressEvent::Note { text: note.clone() });
            }
            if emit_events {
                app.emit("code-gen-note", note.trim()).ok();
            }
            // Up to two rounds, each kept only if the page is better for it:
            // fewer errors, or a different one that is not a syntax error.
            // On E2B the first fixed "getAllTasks is not a function" and the
            // next button then threw "addTask is not a function" (robot,
            // 2026-10-26); one round left it there.
            let better = |now: &[String], then: &[String]| -> bool {
                let broke_syntax = now.iter().any(|e| e.contains("SyntaxError")) && !then.iter().any(|e| e.contains("SyntaxError"));
                !broke_syntax && (now.len() < then.len() || (now.len() == then.len() && now != then))
            };
            let mut current = errors.clone();
            // The app's own fixes cost nothing and do not use up the engine's
            // two rounds: E4B needed const -> let, then the invented Calendar
            // line set aside, before anything was left for the engine.
            let mut engine_rounds = 0;
            // Once an app fix is undone, the rest is the engine's.
            let mut app_fixes_off = false;
            for round in 1..=6 {
                if current.is_empty() || stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                log::info!("The built page reported {} error(s); repair round {round}", current.len());
                let before_repair = completed_content.clone();
                let on_disk: Vec<(String, Option<String>)> = completed_content
                    .iter()
                    .map(|(name, content)| (name.clone(), Some(content.clone())))
                    .collect();
                // The app's own fixes first, the engine only for the rest. Each
                // kind of fix aims at its own kind of error.
                let mut aims: Vec<&str> = Vec::new();
                let mut mechanical = if app_fixes_off { Vec::new() } else { constants_reassigned_fixed(&current, &completed_content) };
                if !mechanical.is_empty() {
                    aims.push("Assignment to constant variable");
                }
                // Read after the const fix, so one file fixed twice keeps both.
                let mut staged = completed_content.clone();
                for (name, fixed) in &mechanical {
                    if let Some(slot) = staged.iter_mut().find(|(n, _)| n == name) {
                        slot.1 = fixed.clone();
                    }
                }
                let constructions = if app_fixes_off { Vec::new() } else { undefined_constructions_removed(&current, &staged) };
                if !constructions.is_empty() {
                    aims.push(" is not defined");
                }
                for (name, fixed) in constructions {
                    mechanical.retain(|(n, _)| *n != name);
                    mechanical.push((name, fixed));
                }
                if mechanical.is_empty() && !app_fixes_off {
                    mechanical = redeclared_names_fixed(&current, &completed_content);
                    if !mechanical.is_empty() {
                        aims.push("has already been declared");
                    }
                }
                if mechanical.is_empty() && !app_fixes_off {
                    mechanical = missing_parameters_given(&current, &completed_content);
                    if !mechanical.is_empty() {
                        aims.push(" is not defined");
                    }
                }
                if mechanical.is_empty() && !app_fixes_off {
                    mechanical = dates_read_back_as_dates(&current, &completed_content);
                    if !mechanical.is_empty() {
                        aims.push("is not a function");
                    }
                }
                if mechanical.is_empty() && !app_fixes_off && current.iter().any(|e| e.contains("Unexpected token '<'")) {
                    let mut tidied = completed_content.clone();
                    let dropped = crate::code_check::without_stray_script_tags(&mut tidied);
                    mechanical = tidied.into_iter().filter(|(name, _)| dropped.contains(name)).collect();
                    if !mechanical.is_empty() {
                        aims.push("Unexpected token '<'");
                    }
                }
                // One bracket too many (Cube 2B's calendar, robot 13 Nov): the browser
                // says "missing ) after argument list" or "Unexpected token".
                const BRACKET_ERRORS: &[&str] = &["missing ) after argument list", "Unexpected token ')'", "Unexpected token '}'", "Unexpected token ']'", "Unexpected end of input"];
                if mechanical.is_empty() && !app_fixes_off {
                    if let Some(aim) = BRACKET_ERRORS.iter().find(|b| current.iter().any(|e| e.contains(*b))) {
                        let mut tidied = completed_content.clone();
                        let taken = crate::code_check::stray_brackets_removed(&mut tidied);
                        for line in &taken {
                            log::info!("{line}");
                        }
                        let changed: Vec<String> = taken.iter().filter_map(|t| t.split(':').next().map(str::to_string)).collect();
                        mechanical = tidied.into_iter().filter(|(name, _)| changed.contains(name)).collect();
                        if !mechanical.is_empty() {
                            aims.push(aim);
                        }
                    }
                }
                // Only on its own: it reads the file as it is now.
                if mechanical.is_empty() && !app_fixes_off {
                    mechanical = rerendered_boxes_replaced(&current, &completed_content);
                    if !mechanical.is_empty() {
                        aims.push("elements share the id");
                    }
                }
                // What the app's own fixes were aimed at: once those are gone the
                // round worked, even if the page now runs far enough to show the
                // next problem. Only their own kind: E4B's const fix cleared its
                // crash, but the duplicate ids it never aimed at were still
                // there, so it was undone (3 errors before, 5 after, 2026-10-27).
                let targeted: Vec<String> = current
                    .iter()
                    .filter(|e| aims.iter().any(|aim| e.contains(aim)))
                    .cloned()
                    .collect();
                let by_the_app = !mechanical.is_empty();
                if mechanical.is_empty() {
                    if engine_rounds == 2 {
                        break;
                    }
                    engine_rounds += 1;
                    let problems = runtime_problems(&current, &completed_content);
                    repair_project_problems(
                        app,
                        loaded_state,
                        stop_flag,
                        prompt,
                        coding_model_path,
                        &plan,
                        &problems,
                        &mut completed_content,
                        &existing_project_context,
                        emit_events,
                        observer,
                    );
                } else {
                    for (name, fixed) in mechanical {
                        if let Some(slot) = completed_content.iter_mut().find(|(n, _)| *n == name) {
                            slot.1 = fixed;
                        }
                    }
                }
                crate::code_project::write_code_project_files_transactional_checked(
                    project_folder,
                    &completed_content,
                    &on_disk,
                )?;
                let mut after = runtime_errors_of(app, project_folder, &completed_content);
                after.extend(asked_buttons_missing(prompt, &project_view(project_folder, &completed_content)));
                let cleared_its_targets = !targeted.is_empty()
                    && !after.iter().any(|e| targeted.contains(e))
                    && !after.iter().any(|e| e.contains("SyntaxError"));
                if after.is_empty() || cleared_its_targets || better(&after, &current) {
                    current = after;
                    continue;
                }
                // Not better: undone. On E2B one repair turned "Cannot set
                // properties of null" into a syntax error and every button
                // died with it (robot, 2026-10-24).
                log::info!(
                    "Repair round {round} left {} error(s) for {} before; keeping the version before it",
                    after.len(),
                    current.len()
                );
                let repaired: Vec<(String, Option<String>)> = completed_content
                    .iter()
                    .map(|(name, content)| (name.clone(), Some(content.clone())))
                    .collect();
                crate::code_project::write_code_project_files_transactional_checked(
                    project_folder,
                    &before_repair,
                    &repaired,
                )?;
                completed_content = before_repair;
                // An app fix that did not help still leaves the engine its
                // rounds: E4B's undone const fix ended the repair with three
                // dead buttons and no engine round tried (2026-10-27).
                if by_the_app && engine_rounds < 2 {
                    app_fixes_off = true;
                    continue;
                }
                break;
            }
        }
        // Checked again only when there was something to fix.
        if !errors.is_empty() {
            report_runtime_errors(app, project_folder, &completed_content, emit_events, observer);
        }
        None
    };

    let Some((file_name, content)) = completed_content.last() else {
        return Err("Stopped before any files were created.".to_string());
    };
    Ok(ProjectGenerationResult {
        files_changed: if pending_review.is_some() { Vec::new() } else { changed_files },
        last_file_name: file_name.clone(),
        last_content: content.clone(),
        verification: None,
        plan,
        pending_review,
        plan_explanation: None,
    })
}

/// Written, or in Manual mode prepared for the person to accept.
fn kit_files_landed(
    project_folder: &str,
    files: &[(String, String)],
    originals: &[(String, Option<String>)],
    build_mode: crate::code_review::BuildMode,
) -> Result<ProjectGenerationResult, String> {
    let pending_review = if build_mode == crate::code_review::BuildMode::Manual {
        Some(crate::code_review::stage(project_folder, files, originals)?)
    } else {
        crate::code_project::write_code_project_files_transactional_checked(project_folder, files, originals)?;
        None
    };
    let changed = if pending_review.is_some() { Vec::new() } else { files.iter().map(|(name, _)| name.clone()).collect() };
    let mut result = kit_result(files, changed);
    result.pending_review = pending_review;
    Ok(result)
}

fn kit_result(files: &[(String, String)], changed: Vec<String>) -> ProjectGenerationResult {
    let page = files.iter().find(|(name, _)| name == "index.html").or(files.first());
    ProjectGenerationResult {
        files_changed: changed,
        last_file_name: page.map_or_else(|| "index.html".to_string(), |(name, _)| name.clone()),
        last_content: page.map_or_else(String::new, |(_, content)| content.clone()),
        verification: None,
        plan: Vec::new(),
        pending_review: None,
        plan_explanation: None,
    }
}

/// The form to fill again, when this change can be made that way: the words and
/// items of a site `site_kit` drew. A new service the long way took 286 s and left
/// a page error (E2B, robot, 2026-10-31).
fn site_form_to_change(prompt: &str, project_folder: &str) -> Option<(String, serde_json::Value)> {
    if !crate::site_kit::fits_the_form(prompt) {
        return None;
    }
    let folder = std::path::Path::new(project_folder);
    let index = std::fs::read_to_string(folder.join("index.html")).ok()?;
    let kept = std::fs::read_to_string(folder.join(crate::site_kit::FORM_FILE)).ok()?;
    crate::site_kit::form_behind(&index, &kept)
}

/// A website: the engine fills one form, `site_kit` draws it. See there. `change`
/// is the first request and the form so far, when this changes a site already drawn.
fn site_from_form(
    app: &AppHandle,
    loaded_state: &Arc<std::sync::Mutex<Option<crate::commands::LoadedState>>>,
    stop_flag: &Arc<std::sync::atomic::AtomicBool>,
    prompt: &str,
    change: Option<(String, serde_json::Value)>,
    project_folder: &str,
    model_path: &str,
    build_mode: crate::code_review::BuildMode,
) -> Result<ProjectGenerationResult, String> {
    crate::commands::ensure_model_loaded(loaded_state, model_path)?;
    let (instruction, grammar, request) = match &change {
        Some((request, form)) => (crate::site_kit::change_prompt(prompt, form), crate::site_kit::change_grammar(request), request.clone()),
        None => (crate::site_kit::form_prompt(prompt), crate::site_kit::form_grammar(prompt), prompt.to_string()),
    };
    let written = {
        let loaded_guard = loaded_state.lock().map_err(|e| format!("Model lock error: {e}"))?;
        let loaded = loaded_guard.as_ref().ok_or_else(|| "No local model is loaded.".to_string())?;
        let mut form_prompt = code_model_prompt_for_model(Some(loaded.model()), model_path, &instruction, false);
        close_thinking_for_code(loaded.model(), model_path, &mut form_prompt);
        crate::inference::generate_form_watched(
            loaded.backend(),
            loaded.model(),
            &form_prompt,
            loaded.context_size().min(code_window_cap()),
            &grammar,
            1_800,
            || !stop_flag.load(Ordering::Relaxed),
        )
        .map_err(|error| error.to_string())?
    };
    if stop_flag.load(Ordering::Relaxed) {
        return Err("stopped".to_string());
    }
    let mut form: serde_json::Value = serde_json::from_str(written.trim()).map_err(|error| format!("{} chars: {error}", written.len()))?;
    if let Some((_, before)) = &change {
        crate::site_kit::prices_kept(&mut form, before);
    }
    let folder = std::path::Path::new(project_folder);
    let mut originals: Vec<(String, Option<String>)> = Vec::new();
    let mut files = crate::site_kit::render(&form, &request).ok_or("nothing that reads")?;
    if change.is_some() {
        // Only the words: the look and the sizes stay as the person left them.
        let index = std::fs::read_to_string(folder.join("index.html")).map_err(|e| e.to_string())?;
        if let Some(mark) = ["atelier", "street", "bloom", "noir", "grove", "studio"].iter().find(|id| index.contains(&format!("class=\"s-{id}\""))) {
            form["style"] = (*mark).into();
            files = crate::site_kit::render(&form, &request).ok_or("nothing that reads")?;
        }
        files.retain(|(name, _)| name == "index.html");
        originals.push(("index.html".to_string(), Some(index)));
        let kept = std::fs::read_to_string(folder.join(crate::site_kit::FORM_FILE)).map_err(|e| e.to_string())?;
        originals.push((crate::site_kit::FORM_FILE.to_string(), Some(kept)));
    } else {
        originals.extend(files.iter().map(|(name, _)| (name.clone(), None)));
        originals.push((crate::site_kit::FORM_FILE.to_string(), None));
    }
    files.push((crate::site_kit::FORM_FILE.to_string(), crate::site_kit::kept_form(&request, &form)));
    let result = kit_files_landed(project_folder, &files, &originals, build_mode)?;
    log::info!("Website drawn from the form: {} chars written by the engine, look {}", written.len(), form.get("style").and_then(|s| s.as_str()).unwrap_or("?"));
    if result.pending_review.is_none() {
        let errors = runtime_errors_of(app, project_folder, &files);
        if !errors.is_empty() {
            log::warn!("The drawn website reported {} error(s): {}", errors.len(), errors.join(" | "));
        }
    }
    Ok(result)
}

/// A site asked for in the chat: the same form the Code tab fills, drawn as one
/// page for the chat's card. Chat pages written the long way took E2B 82-104 s and
/// E4B 193-465 s and looked plainer (robot, 2026-11-01). None sends it the long way.
pub(crate) fn site_page_for_chat(
    backend: &llama_cpp_2::llama_backend::LlamaBackend,
    model: &llama_cpp_2::model::LlamaModel,
    model_path: &str,
    context_size: u32,
    request: &str,
    keep_going: impl Fn() -> bool,
) -> Option<(String, String)> {
    let mut prompt = code_model_prompt_for_model(Some(model), model_path, &crate::site_kit::form_prompt(request), false);
    close_thinking_for_code(model, model_path, &mut prompt);
    let grammar = crate::site_kit::form_grammar(request);
    let written = crate::inference::generate_form_watched(backend, model, &prompt, context_size.min(code_window_cap()), &grammar, 1_800, keep_going)
        .map_err(|error| log::warn!("The chat's site form failed: {error}"))
        .ok()?;
    let form: serde_json::Value = serde_json::from_str(written.trim())
        .map_err(|error| log::warn!("The chat's site form did not read: {} chars: {error}", written.len()))
        .ok()?;
    let page = crate::site_kit::single_page(&crate::site_kit::render(&form, request)?)?;
    let title = form.get("name").and_then(|name| name.as_str()).unwrap_or("Web page").replace('"', "'");
    log::info!("A chat site drawn from the form: {} chars written by the engine", written.len());
    Some((title, crate::site_kit::page_with_form(&page, request, &form)))
}

/// A change to a site this chat drew, made as the Code tab makes one: the look by code
/// at once, the words by filling the form again. None: the form has no place for it,
/// and the engine writes the page the long way as before.
pub(crate) fn site_change_for_chat(
    backend: &llama_cpp_2::llama_backend::LlamaBackend,
    model: &llama_cpp_2::model::LlamaModel,
    model_path: &str,
    context_size: u32,
    change: &str,
    site: &crate::site_kit::ChatSite,
    keep_going: impl Fn() -> bool,
) -> Option<(String, String)> {
    let title_of = |form: &serde_json::Value| form.get("name").and_then(|name| name.as_str()).unwrap_or("Web page").replace('"', "'");
    let page_of = |index: &str, css: &str| crate::site_kit::single_page(&[("index.html".to_string(), index.to_string()), ("style.css".to_string(), css.to_string()), ("script.js".to_string(), site.script.clone())]);
    if let Some(changed) = crate::site_kit::restyled(change, &site.index, &site.css) {
        let file = |name: &str, before: &str| changed.iter().find(|(n, _)| n == name).map_or(before.to_string(), |(_, text)| text.clone());
        let page = page_of(&file("index.html", &site.index), &file("style.css", &site.css))?;
        log::info!("A change to the chat site's look, done without the engine");
        return Some((title_of(&site.form), crate::site_kit::page_with_form(&page, &site.request, &site.form)));
    }
    if !crate::site_kit::fits_the_form(change) {
        return None;
    }
    let mut prompt = code_model_prompt_for_model(Some(model), model_path, &crate::site_kit::change_prompt(change, &site.form), false);
    close_thinking_for_code(model, model_path, &mut prompt);
    let grammar = crate::site_kit::change_grammar(&site.request);
    let written = crate::inference::generate_form_watched(backend, model, &prompt, context_size.min(code_window_cap()), &grammar, 1_800, keep_going)
        .map_err(|error| log::warn!("The chat site's change form failed: {error}"))
        .ok()?;
    let mut form: serde_json::Value = serde_json::from_str(written.trim()).ok()?;
    crate::site_kit::prices_kept(&mut form, &site.form);
    // Only the words: the look and the sizes stay as the person left them.
    if let Some(look) = crate::site_kit::look_of(&site.index) {
        form["style"] = look.into();
    }
    let files = crate::site_kit::render(&form, &site.request)?;
    let page = page_of(&files.iter().find(|(name, _)| name == "index.html")?.1, &site.css)?;
    log::info!("A change to the chat site's words: {} chars written by the engine", written.len());
    Some((title_of(&form), crate::site_kit::page_with_form(&page, &site.request, &form)))
}

/// A colour or a size on a site `site_kit` drew: done by the app, in a moment.
fn site_changed_by_code(prompt: &str, project_folder: &str, build_mode: crate::code_review::BuildMode) -> Option<Result<ProjectGenerationResult, String>> {
    let folder = std::path::Path::new(project_folder);
    let index = std::fs::read_to_string(folder.join("index.html")).ok()?;
    let css = std::fs::read_to_string(folder.join("style.css")).ok()?;
    let changed = crate::site_kit::restyled(prompt, &index, &css)?;
    let originals: Vec<(String, Option<String>)> = changed
        .iter()
        .map(|(name, _)| (name.clone(), Some(if name == "index.html" { index.clone() } else { css.clone() })))
        .collect();
    log::info!("A change to the site's look, done without the engine");
    Some(kit_files_landed(project_folder, &changed, &originals, build_mode))
}

/// The plan, written for the person rather than for the coding engine.
///
/// Plan mode used to answer with the file list alone — "index.html: main
/// page, style.css: styles" — which says what files appear and nothing about
/// what they will GET (Hector, 2026-09-27: "the worst plan ever"). One short
/// extra answer, only in Plan mode, where a plan is exactly what was asked for.
fn explain_plan(
    loaded_state: &Arc<std::sync::Mutex<Option<crate::commands::LoadedState>>>,
    model_path: &str,
    request: &str,
    plan: &[crate::pro_plan::PlannedFile],
) -> Option<String> {
    let files = plan
        .iter()
        .map(|file| format!("- {}: {}", file.file_name, file.brief))
        .collect::<Vec<_>>()
        .join("\n");
    let instruction = format!(
        "Someone asked for this:\n{}\n\nThe files that will be written:\n{files}\n\n\
         Write the plan FOR THEM, in plain words, in the language they wrote in. Use exactly \
         these three headings, in bold:\n\
         **What you'll get** — two or three sentences: what it will be, what they will see and \
         be able to do.\n\
         **How it will work** — three to five short bullet points.\n\
         **Steps** — a numbered list, one line each, in the order it will be built.\n\
         No code, no file names in the first section, under 180 words. End by saying they can \
         change anything in the plan, or tell you to go ahead.",
        head_chars(request, 1_200)
    );
    let guard = loaded_state.lock().ok()?;
    let loaded = guard.as_ref()?;
    let mut prompt = code_model_prompt_for_model(Some(loaded.model()), model_path, &instruction, false);
    close_thinking_for_code(loaded.model(), model_path, &mut prompt);
    let text = crate::inference::generate_with(
        loaded.backend(),
        loaded.model(),
        &prompt,
        360,
        loaded.context_size().min(4_096),
    )
    .map_err(|error| log::warn!("Could not write the plan in words: {error}"))
    .ok()?;
    let text = text.trim();
    (text.chars().count() > 40).then(|| text.to_string())
}

/// The buttons a request names: "a button to add a habit" -> ("add", "habit"),
/// "un botón para añadir un hábito" -> ("anadir", "habito").
fn buttons_asked(prompt: &str) -> Vec<(String, String)> {
    const LEAD: &[&str] = &["button", "buttons", "boton", "botones"];
    const FOR: &[&str] = &["to", "for", "para", "que"];
    const FILLER: &[&str] = &["a", "an", "the", "new", "un", "una", "el", "la", "los", "las", "nuevo", "nueva", "each", "cada", "it", "them"];
    let plain = crate::routing::normalize(prompt);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let mut asked: Vec<(String, String)> = Vec::new();
    for (i, word) in words.iter().enumerate() {
        if !LEAD.contains(word) || !words.get(i + 1).is_some_and(|w| FOR.contains(w)) {
            continue;
        }
        let Some(verb) = words.get(i + 2) else { continue };
        let thing = words[i + 3..].iter().find(|w| !FILLER.contains(w));
        if let Some(thing) = thing.filter(|t| t.chars().count() >= 4 && t.chars().all(|c| c.is_ascii_alphanumeric())) {
            asked.push((verb.to_string(), thing.to_string()));
        }
    }
    asked
}

/// A button the request names that the finished page does not have: "add a habit
/// tracker: a box and a button to add a habit" came back from E2B with habits as
/// checkboxes and no way to add one, and nothing on the page threw (robot,
/// 2026-11-05). The words it is for ("habit", "hábito") are looked for in every
/// button's words, id and class.
fn asked_buttons_missing(prompt: &str, files: &[(String, String)]) -> Vec<String> {
    let asked = buttons_asked(prompt);
    const FOR: &[&str] = &["to", "for", "para", "que"];
    if asked.is_empty() {
        return Vec::new();
    }
    // Every button's words, id and class, in the page and in what scripts write.
    let mut buttons = String::new();
    for (_, content) in files {
        let lower = crate::text_safe::lower(&content);
        for (at, _) in lower.match_indices("<button") {
            let end = lower[at..].find("</button>").map_or(lower.len().min(at + 300), |e| at + e);
            buttons.push_str(&lower[at..end]);
            buttons.push('\n');
        }
        for (at, _) in lower.match_indices("createelement('button')").chain(lower.match_indices("createelement(\"button\")")) {
            let end = (at + 400).min(lower.len());
            let end = (0..=end).rev().find(|i| lower.is_char_boundary(*i)).unwrap_or(at);
            buttons.push_str(&lower[at..end]);
            buttons.push('\n');
        }
    }
    // The words shown on each page button: "Start" alone is a button to start.
    let labels: Vec<String> = files
        .iter()
        .flat_map(|(_, content)| {
            content.split("<button").skip(1).filter_map(|part| {
                let text = part.split_once('>')?.1.split("</button>").next()?;
                Some(crate::routing::normalize(text))
            }).collect::<Vec<_>>()
        })
        .collect();
    let buttons = crate::routing::normalize(&buttons).replace(' ', "");
    asked
        .into_iter()
        .filter(|(verb, thing)| {
            let stem: String = thing.chars().take(5).collect();
            !buttons.contains(&stem) && !labels.iter().any(|label| label == verb)
        })
        .map(|(verb, thing)| format!("The request asks for a button to {verb} {thing}, and the page has no such button: add the box and the button for it and make the button {verb} the {thing} to the list the page shows"))
        .collect()
}

/// Open the finished page in a hidden window and say what it threw.
///
/// Silent when there is no page, when nothing goes wrong, or when the check
/// itself cannot run: a build is never held up by this.
fn runtime_errors_of(app: &AppHandle, project_folder: &str, files: &[(String, String)]) -> Vec<String> {
    let Some(path) = entry_page(project_folder, files) else {
        return Vec::new();
    };
    crate::code_smoke::errors_when_opened(app, std::path::Path::new(project_folder), &path)
}

/// The page to open: the index.html this run wrote, or else the one already
/// in the project. A change that rewrote only the scripts was never opened:
/// "add a habit tracker" left all four calendar buttons dead behind
/// "getAllTasks is not a function", unchecked and unrepaired (E2B, Mellum and
/// E4B, robot, 2026-10-24).
fn entry_page(project_folder: &str, files: &[(String, String)]) -> Option<std::path::PathBuf> {
    let written = files
        .iter()
        .map(|(name, _)| name)
        .find(|name| {
            let lower = crate::text_safe::lower(&name);
            lower == "index.html" || lower.ends_with("/index.html")
        })
        .map(|name| name.as_str())
        .unwrap_or("index.html");
    let path = std::path::Path::new(project_folder).join(written);
    path.exists().then_some(path)
}

/// "Assignment to constant variable" put right without the engine: the name
/// assigned on the failing line was declared with `const`, so it becomes
/// `let`. Shown the very line, E4B left the error as it was (robot,
/// 2026-10-26); the cause is mechanical, so the fix is too. Returns the files
/// that changed.
/// Pictures a page names and nothing made ("product1.jpg"): an engine that
/// writes text cannot make them, so repair rounds never could. They showed as
/// broken pictures, and white headings on a missing hero picture could not be
/// read (a clothing shop, E4B and E2B, robot 2026-10-31). They point to one grey
/// stand-in, written once, for the person to replace. Returns how many changed.
fn missing_pictures_filled(files: &mut Vec<(String, String)>, on_disk: impl Fn(&str) -> bool) -> usize {
    const STAND_IN: &str = "no-picture.svg";
    const STAND_IN_DRAWING: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"800\" height=\"600\"><rect width=\"100%\" height=\"100%\" fill=\"#a8adb3\"/></svg>\n";
    const ENDINGS: &[&str] = &[".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".svg"];
    let known: Vec<String> = files.iter().map(|(name, _)| name.replace('\\', "/")).collect();
    let mut filled = 0;
    for (name, content) in files.iter_mut() {
        let plain_name = name.replace('\\', "/");
        let lower_name = crate::text_safe::lower(&plain_name);
        if ![".html", ".htm", ".css", ".js"].iter().any(|end| lower_name.ends_with(end)) {
            continue;
        }
        let folder = plain_name.rsplit_once('/').map_or("", |(dir, _)| dir);
        let depth = if folder.is_empty() { 0 } else { folder.split('/').count() };
        let target = format!("{}{STAND_IN}", "../".repeat(depth));
        let mut out = String::with_capacity(content.len());
        let mut rest = content.as_str();
        while let Some(at) = ["src=", "url("].iter().filter_map(|mark| rest.find(mark).map(|i| i + mark.len())).min() {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'');
            if let Some(quote) = quote {
                out.push(quote);
                rest = &rest[1..];
            }
            let end = rest
                .find(|c: char| match quote {
                    Some(q) => c == q || c == '\n',
                    None => c == ')' || c == '>' || c.is_whitespace(),
                })
                .unwrap_or(rest.len());
            let value = &rest[..end];
            let path = value.split(['?', '#']).next().unwrap_or(value);
            let lower = crate::text_safe::lower(&path);
            let local = !lower.contains("://")
                && !lower.starts_with("//")
                && !lower.starts_with("data:")
                && !lower.contains(['$', '{', '+'])
                && ENDINGS.iter().any(|ending| lower.ends_with(ending));
            let file_name = path.rsplit('/').next().unwrap_or(path);
            let made = known.iter().any(|known_name| known_name.rsplit('/').next() == Some(file_name));
            let beside = if folder.is_empty() { path.to_string() } else { format!("{folder}/{path}") };
            if local && !made && !on_disk(&beside) && !on_disk(path.trim_start_matches('/')) {
                out.push_str(&target);
                filled += 1;
            } else {
                out.push_str(value);
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        *content = out;
    }
    if filled > 0 && !known.iter().any(|name| name == STAND_IN) && !on_disk(STAND_IN) {
        files.push((STAND_IN.to_string(), STAND_IN_DRAWING.to_string()));
    }
    filled
}

/// "Identifier 'x' has already been declared" stops a whole script, every button
/// with it, and the engine's repair could not touch a line that appears twice
/// (Mellum calendar, robot, 2026-10-31). A line repeated word for word goes; a
/// second declaration with another value becomes an assignment.
fn redeclared_names_fixed(errors: &[String], files: &[(String, String)]) -> Vec<(String, String)> {
    let mut changed: Vec<(String, String)> = Vec::new();
    for error in errors.iter().filter(|error| error.contains("has already been declared")) {
        let Some(name) = error.split("Identifier '").nth(1).and_then(|rest| rest.split('\'').next()) else { continue };
        for (file, content) in files.iter().filter(|(file, _)| file.to_lowercase().ends_with(".js")) {
            let base = file.rsplit('/').next().unwrap_or(file);
            if error.contains(".js") && !error.contains(&format!("({base}")) {
                continue;
            }
            let current = changed.iter().find(|(n, _)| n == file).map_or(content.as_str(), |(_, c)| c.as_str()).to_string();
            let Some(mut out) = without_second_declaration(&current, name) else {
                // Declared once here and once in another script on the same page: Cube 4B's
                // prioridad.js repeated script.js's `const STORAGE_KEY` and every later change
                // to the to-do board failed to load (robot, B04, 18 Nov).
                if let Some((other, theirs, mine)) = declared_in_another_script(file, &current, name, files, &changed) {
                    log::info!("{file}: '{name}' was already declared in {other}, so this one goes");
                    changed.retain(|(n, _)| n != file);
                    changed.push((file.clone(), mine));
                    if let Some(theirs) = theirs {
                        changed.retain(|(n, _)| n != &other);
                        changed.push((other, theirs));
                    }
                }
                continue;
            };
            log::info!("{file}: '{name}' was declared twice, so the second is gone");
            // The browser names only the first: a file whose second half started over named
            // one more each round, six rounds for six names (robot, Cube 4B budget tracker,
            // 14 Nov). Every other top-level name declared twice goes in the same pass.
            for other in top_level_declared_twice(&out) {
                if let Some(fixed) = without_second_declaration(&out, &other) {
                    log::info!("{file}: '{other}' was declared twice too, so the second is gone");
                    out = fixed;
                }
            }
            changed.retain(|(n, _)| n != file);
            changed.push((file.clone(), out));
        }
    }
    changed
}

/// `name` declared at the top of `file` and at the top of another script: this file's line goes
/// when it is the same, or becomes an assignment (and the other's `const` a `let`) when it sets
/// another value. (other file, its new text if it changed, this file's new text).
fn declared_in_another_script(file: &str, current: &str, name: &str, files: &[(String, String)], changed: &[(String, String)]) -> Option<(String, Option<String>, String)> {
    let top_declaration = |text: &str| -> Option<(usize, String)> {
        text.lines().enumerate().find_map(|(at, line)| {
            if line.starts_with([' ', '\t']) {
                return None;
            }
            let tail = ["const ", "let ", "var "].iter().find_map(|word| line.strip_prefix(word))?;
            let after = tail.strip_prefix(name)?;
            let after = after.trim_start();
            ((after.starts_with('=') && !after.starts_with("==")) || after.starts_with(';')).then(|| (at, line.to_string()))
        })
    };
    let (mine_at, mine_line) = top_declaration(current)?;
    let (other, other_text) = files
        .iter()
        .filter(|(other, _)| other != file && other.to_lowercase().ends_with(".js"))
        .map(|(other, content)| (other.clone(), changed.iter().find(|(n, _)| n == other).map_or(content.clone(), |(_, c)| c.clone())))
        .find(|(_, text)| top_declaration(text).is_some())?;
    let (_, their_line) = top_declaration(&other_text)?;
    let lines: Vec<&str> = current.split_inclusive('\n').collect();
    let mut mine = String::with_capacity(current.len());
    let same = mine_line.trim() == their_line.trim();
    for (at, line) in lines.iter().enumerate() {
        if at != mine_at {
            mine.push_str(line);
        } else if !same {
            mine.push_str(line.split_once(' ').map_or("", |(_, tail)| tail));
        }
    }
    let theirs = (!same && their_line.starts_with("const ")).then(|| other_text.replacen(&their_line, &format!("let {}", &their_line["const ".len()..]), 1));
    Some((other, theirs, mine))
}

/// `current` with `name`'s later declarations at the first one's depth gone: a line repeated
/// word for word is dropped, one with another value becomes an assignment (and a `const`
/// first declaration becomes `let`). None when it is declared once.
fn without_second_declaration(current: &str, name: &str) -> Option<String> {
    let declares = |line: &str| {
        let body = line.trim_start();
        ["const ", "let ", "var "].iter().find_map(|word| body.strip_prefix(word)).and_then(|tail| tail.strip_prefix(name)).is_some_and(|after| {
            let after = after.trim_start();
            (after.starts_with('=') && !after.starts_with("==")) || after.starts_with(';') || after.is_empty()
        })
    };
    let lines: Vec<&str> = current.split_inclusive('\n').collect();
    let found: Vec<usize> = (0..lines.len()).filter(|at| declares(lines[*at])).collect();
    let indent = |line: &str| line.len() - line.trim_start().len();
    let &first = found.first()?;
    let again: Vec<usize> = found[1..].iter().copied().filter(|at| indent(lines[*at]) == indent(lines[first])).collect();
    if again.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(current.len());
    for (at, line) in lines.iter().enumerate() {
        if at == first && again.iter().any(|later| lines[*later].trim() != line.trim()) && line.trim_start().starts_with("const ") {
            let lead = indent(line);
            out.push_str(&line[..lead]);
            out.push_str("let ");
            out.push_str(&line[lead + "const ".len()..]);
        } else if again.contains(&at) {
            if line.trim() == lines[first].trim() {
                continue;
            }
            let lead = indent(line);
            out.push_str(&line[..lead]);
            out.push_str(line[lead..].split_once(' ').map_or("", |(_, tail)| tail));
        } else {
            out.push_str(line);
        }
    }
    Some(out)
}

/// Names a file declares with const/let/var two or more times at the top level.
fn top_level_declared_twice(content: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut twice: Vec<String> = Vec::new();
    for line in content.lines().filter(|line| !line.starts_with([' ', '\t'])) {
        let Some(tail) = ["const ", "let ", "var "].iter().find_map(|word| line.strip_prefix(word)) else { continue };
        let name: String = tail.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
        if name.is_empty() {
            continue;
        }
        if seen.contains(&name) {
            if !twice.contains(&name) {
                twice.push(name);
            }
        } else {
            seen.push(name);
        }
    }
    twice
}

fn constants_reassigned_fixed(errors: &[String], files: &[(String, String)]) -> Vec<(String, String)> {
    let mut changed: Vec<(String, String)> = Vec::new();
    for error in errors.iter().filter(|error| error.contains("Assignment to constant variable")) {
        for (name, content) in files {
            let base = name.rsplit('/').next().unwrap_or(name);
            let Some(after) = error.split(&format!("({base}:")).nth(1) else { continue };
            let Some(number) = after.split(')').next().and_then(|n| n.parse::<usize>().ok()) else { continue };
            let current = changed.iter().find(|(n, _)| n == name).map(|(_, c)| c.clone()).unwrap_or_else(|| content.clone());
            let Some(line) = current.lines().nth(number.saturating_sub(1)) else { continue };
            // The name assigned: "count = …", "count += 1", "count++", "++count".
            let trimmed = line.trim_start().trim_start_matches("++").trim_start_matches("--");
            let assigned: String = trimmed.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').collect();
            let rest = trimmed[assigned.len()..].trim_start();
            let assigns = rest.starts_with("++")
                || rest.starts_with("--")
                || (rest.contains('=') && !rest.starts_with("==") && !rest.starts_with("=>")
                    && rest.split('=').next().is_some_and(|op| op.trim().chars().all(|c| "+-*/%&|^<>".contains(c))));
            if assigned.is_empty() || assigned.chars().next().is_some_and(|c| c.is_ascii_digit()) || !assigns {
                continue;
            }
            // Its declaration, as a whole word: "const count =" or "const count;".
            let mut fixed = String::with_capacity(current.len());
            let mut done = false;
            for decl in current.split_inclusive('\n') {
                let lead = decl.len() - decl.trim_start().len();
                let body = &decl[lead..];
                let declares = body.strip_prefix("const ").map(str::trim_start).is_some_and(|tail| {
                    tail.strip_prefix(assigned.as_str()).is_some_and(|after_name| {
                        after_name.trim_start().starts_with('=') || after_name.trim_start().starts_with(';')
                    })
                });
                if declares && !done {
                    fixed.push_str(&decl[..lead]);
                    fixed.push_str("let ");
                    fixed.push_str(&body["const ".len()..]);
                    done = true;
                } else {
                    fixed.push_str(decl);
                }
            }
            if done {
                log::info!("{name}: '{assigned}' is assigned again, so it is declared with let instead of const");
                changed.retain(|(n, _)| n != name);
                changed.push((name.clone(), fixed));
            }
        }
    }
    changed
}

/// "N elements share the id X": the function that builds X makes a fresh box
/// and adds it to the page every time it runs, without taking the last one
/// away. E4B's renderHabitTracker() ran on every calendar redraw and stacked
/// four trackers, four "Add Habit" buttons, only the first wired (robot,
/// 2026-10-26). The function now removes its previous box first, found by the
/// class (or id) it gives that box.
fn rerendered_boxes_replaced(errors: &[String], files: &[(String, String)]) -> Vec<(String, String)> {
    let mut changed: Vec<(String, String)> = Vec::new();
    for error in errors.iter().filter(|e| e.contains("elements share the id")) {
        let Some(id) = error.split('"').nth(1) else { continue };
        for (name, content) in files {
            if !name.ends_with(".js") {
                continue;
            }
            let current = changed.iter().find(|(n, _)| n == name).map(|(_, c)| c.clone()).unwrap_or_else(|| content.clone());
            let sets_id = |text: &str| {
                text.contains(&format!(".id = '{id}'")) || text.contains(&format!(".id = \"{id}\"")) || text.contains(&format!("id=\"{id}\""))
            };
            let Some((function, block)) = js_definitions(&current).into_iter().find(|(_, text)| sets_id(text)) else { continue };
            // The first box the function makes, and the class or id it gets.
            let Some(box_var) = block.lines().find_map(|line| {
                let line = line.trim();
                let rest = ["const ", "let ", "var "].iter().find_map(|kw| line.strip_prefix(kw))?;
                let (var, value) = rest.split_once('=')?;
                value.trim().starts_with("document.createElement(").then(|| var.trim().to_string())
            }) else {
                continue;
            };
            let marker = |attr: &str| {
                block.lines().find_map(|line| {
                    let line = line.trim();
                    let value = line.strip_prefix(&format!("{box_var}.{attr} = "))?.trim().trim_end_matches(';');
                    let quoted = value.trim_matches(|c| c == '\'' || c == '"');
                    (value.len() == quoted.len() + 2 && !quoted.contains(' ') && !quoted.is_empty()).then(|| quoted.to_string())
                })
            };
            let removal = if let Some(class) = marker("className") {
                format!("document.querySelectorAll('.{class}').forEach((old) => old.remove()); // GreenCube: drawn again, so the last one goes first")
            } else if let Some(box_id) = marker("id") {
                format!("document.getElementById('{box_id}')?.remove(); // GreenCube: drawn again, so the last one goes first")
            } else {
                continue;
            };
            // A class the page itself also uses would take that away too,
            // unless the page's box is one more copy: it holds the very id
            // that is doubled. E4B's index.html had its own habit tracker
            // with addHabitBtn, and four more were drawn over it (2026-10-27).
            let page_copy = files.iter().any(|(n, c)| n.ends_with(".html") && (c.contains(&format!("id=\"{id}\"")) || c.contains(&format!("id='{id}'"))));
            let page_uses = |m: &str| !page_copy && files.iter().any(|(n, c)| n.ends_with(".html") && c.contains(m));
            if block.contains("GreenCube: drawn again") || marker("className").is_some_and(|c| page_uses(&c)) || marker("id").is_some_and(|i| page_uses(&i)) {
                continue;
            }
            let Some(first_newline) = block.find('\n') else { continue };
            let indent = block[first_newline + 1..].chars().take_while(|c| c.is_whitespace()).collect::<String>();
            let fixed_block = format!("{}\n{indent}{removal}{}", &block[..first_newline], &block[first_newline..]);
            if !current.contains(&block) {
                continue;
            }
            let fixed = current.replacen(&block, &fixed_block, 1);
            log::info!("{name}: {function}() is drawn again and again, so it now removes its last box first");
            changed.retain(|(n, _)| n != name);
            changed.push((name.clone(), fixed));
        }
    }
    changed
}

/// "x is not defined" inside a function declared with no parameters that the
/// project calls with x: the function was meant to take it. Mellum's
/// renderCalendar() read prevYear while its "<" button called
/// renderCalendar(prevYear, prevMonthYear), so the page died on opening
/// (robot, 2026-10-26). The function gets the names that call passes.
fn missing_parameters_given(errors: &[String], files: &[(String, String)]) -> Vec<(String, String)> {
    let mut changed: Vec<(String, String)> = Vec::new();
    for error in errors.iter().filter(|e| e.contains(" is not defined")) {
        let Some(missing) = error.split(" is not defined").next().and_then(|head| head.rsplit(' ').next()) else { continue };
        for (name, content) in files {
            let base = name.rsplit('/').next().unwrap_or(name);
            let Some(line) = error.split(&format!("({base}:")).nth(1).and_then(|a| a.split(')').next()).and_then(|n| n.parse::<usize>().ok()) else {
                continue;
            };
            let current = changed.iter().find(|(n, _)| n == name).map(|(_, c)| c.clone()).unwrap_or_else(|| content.clone());
            // The function the failing line is in, declared with "()".
            let Some((function, block)) = js_definitions(&current).into_iter().find(|(_, block)| {
                let Some(at) = current.find(block.as_str()) else { return false };
                let first = current[..at].matches('\n').count() + 1;
                (first..first + block.lines().count()).contains(&line) && block.lines().next().is_some_and(|l| l.contains("()"))
            }) else {
                continue;
            };
            // A call that passes plain names, the missing one among them.
            let call = format!("{function}(");
            let args = files.iter().map(|(n, c)| if n == name { current.as_str() } else { c.as_str() }).find_map(|source| {
                source.match_indices(&call).find_map(|(at, _)| {
                    if at > 0 && source[..at].chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                        return None;
                    }
                    let inside = source[at + call.len()..].split(')').next()?;
                    let names: Vec<&str> = inside.split(',').map(str::trim).collect();
                    let plain = names.iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$'));
                    (plain && names.contains(&missing)).then(|| names.join(", "))
                })
            });
            let Some(args) = args else { continue };
            let header = block.lines().next().unwrap_or_default();
            let fixed_block = block.replacen(header, &header.replacen(&format!("{function}()"), &format!("{function}({args})"), 1), 1);
            let fixed = current.replacen(&block, &fixed_block, 1);
            if fixed == current {
                continue;
            }
            log::info!("{name}: {function}() reads {missing}, which its callers pass, so it now takes ({args})");
            changed.retain(|(n, _)| n != name);
            changed.push((name.clone(), fixed));
        }
    }
    changed
}

/// A method or function as written: its name, and its whole text from the
/// line that opens it to the brace that closes it.
fn js_definitions(source: &str) -> Vec<(String, String)> {
    const NOT_NAMES: &[&str] = &["if", "for", "while", "switch", "catch", "function", "constructor", "return", "else"];
    let lines: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let head = trimmed.strip_prefix("async ").unwrap_or(trimmed);
        let head = head.strip_prefix("function ").unwrap_or(head);
        let name: String = head.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').collect();
        let after = head[name.len()..].trim_start();
        if name.is_empty() || NOT_NAMES.contains(&name.as_str()) || !after.starts_with('(') || !line.trim_end().ends_with('{') {
            continue;
        }
        // One parameter list, then the body: "addTask(date, text) {".
        if !after.split(')').nth(1).is_some_and(|rest| rest.trim() == "{") {
            continue;
        }
        let mut depth = 0i32;
        for (end, body) in lines.iter().enumerate().skip(start) {
            depth += body.matches('{').count() as i32 - body.matches('}').count() as i32;
            if depth <= 0 {
                found.push((name.clone(), lines[start..=end].join("\n")));
                break;
            }
        }
    }
    found
}

/// A change that rewrote a file and dropped what the rest of the project still
/// calls: asked to add a habit tracker, E2B rewrote taskManager.js with habit
/// methods only, app.js still called addTask and getAllTasks, and the buttons
/// died (robot, 2026-10-26). The old definitions are put back before the files
/// are written. Only into a file with one class (for methods) or at its end
/// (for functions), and only names something still calls.
fn restore_dropped_definitions(
    project_folder: &str,
    originals: &[(String, Option<String>)],
    files: &mut [(String, String)],
) {
    // Everything that could call: this change's files and the rest on disk.
    let mut callers: Vec<String> = files.iter().filter(|(name, _)| name.ends_with(".js")).map(|(_, c)| c.clone()).collect();
    if let Ok(entries) = walk_js(std::path::Path::new(project_folder), 3) {
        for (path, content) in entries {
            let changed = files.iter().any(|(name, _)| path.ends_with(&name.replace('\\', "/")));
            if !changed {
                callers.push(content);
            }
        }
    }
    for (name, content) in files.iter_mut() {
        if !name.ends_with(".js") {
            continue;
        }
        let Some(Some(old)) = originals.iter().find(|(n, _)| n == name).map(|(_, c)| c.clone()) else { continue };
        let now: HashSet<String> = js_definitions(content).into_iter().map(|(n, _)| n).collect();
        let classes = content.matches("class ").count();
        let mut restored = Vec::new();
        for (method, text) in js_definitions(&old) {
            if now.contains(&method) || restored.iter().any(|(m, _): &(String, String)| *m == method) {
                continue;
            }
            let called = callers.iter().any(|source| source.contains(&format!(".{method}(")) || source.contains(&format!(" {method}(")));
            if called {
                restored.push((method, text));
            }
        }
        if restored.is_empty() {
            continue;
        }
        let is_method = |text: &str| !text.trim_start().starts_with("function ") && !text.trim_start().starts_with("async function ");
        let methods: Vec<&(String, String)> = restored.iter().filter(|(_, t)| is_method(t)).collect();
        let functions: Vec<&(String, String)> = restored.iter().filter(|(_, t)| !is_method(t)).collect();
        if !methods.is_empty() && classes == 1 {
            if let Some(close) = content.rfind('}') {
                let block: String = methods.iter().map(|(_, t)| format!("\n{t}\n")).collect();
                content.insert_str(close, &block);
            }
        }
        for (_, text) in &functions {
            content.push_str(&format!("\n{text}\n"));
        }
        let names: Vec<&str> = restored.iter().map(|(m, _)| m.as_str()).collect();
        log::info!("{name}: the change dropped {} still in use; put back", names.join(", "));
    }
}

/// The project's web files as they will be once this run's files are written:
/// what is on disk, with this run's versions in place of the old ones.
fn project_view(project_folder: &str, written: &[(String, String)]) -> Vec<(String, String)> {
    const KINDS: &[&str] = &[".html", ".htm", ".js", ".mjs", ".css", ".json", ".ts", ".tsx", ".jsx"];
    fn walk(root: &std::path::Path, folder: &std::path::Path, depth: usize, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().to_string();
            if file_name.starts_with('.') || file_name == "node_modules" {
                continue;
            }
            if path.is_dir() {
                if depth > 0 {
                    walk(root, &path, depth - 1, out);
                }
            } else if KINDS.iter().any(|kind| file_name.to_lowercase().ends_with(kind)) {
                if let (Ok(relative), Ok(content)) = (path.strip_prefix(root), std::fs::read_to_string(&path)) {
                    out.push((relative.to_string_lossy().replace('\\', "/"), content));
                }
            }
        }
    }
    let root = std::path::Path::new(project_folder);
    let mut view = Vec::new();
    walk(root, root, 3, &mut view);
    for (name, content) in written {
        let key = name.replace('\\', "/");
        match view.iter_mut().find(|(n, _)| *n == key) {
            Some(slot) => slot.1 = content.clone(),
            None => view.push((key, content.clone())),
        }
    }
    view
}

fn walk_js(folder: &std::path::Path, depth: usize) -> std::io::Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with('.') || file_name == "node_modules" {
            continue;
        }
        if path.is_dir() && depth > 0 {
            out.extend(walk_js(&path, depth - 1).unwrap_or_default());
        } else if file_name.ends_with(".js") {
            if let Ok(content) = std::fs::read_to_string(&path) {
                out.push((path.to_string_lossy().replace('\\', "/"), content));
            }
        }
    }
    Ok(out)
}

/// "X is not defined" where the failing line only builds an X that nothing in
/// the project defines: `const calendar = new Calendar(app);`. It can only
/// throw, and everything after it in the same start-up never ran: asked to add
/// a habit tracker, E4B appended `new Calendar(...)` and `calendar.init()` to a
/// page that draws with renderCalendar(), and every habit button died (robot,
/// 2026-10-26; the engine's own repair failed twice). The line and the calls
/// on what it would have made are turned into comments, so the rest runs.
fn undefined_constructions_removed(errors: &[String], files: &[(String, String)]) -> Vec<(String, String)> {
    let mut changed: Vec<(String, String)> = Vec::new();
    for error in errors.iter().filter(|error| error.contains(" is not defined")) {
        let Some(class) = error
            .split(" is not defined")
            .next()
            .and_then(|head| head.rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).next())
            .filter(|name| name.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        else {
            continue;
        };
        // Defined anywhere after all (a load-order problem, not this one): leave it.
        let defined = files.iter().any(|(_, content)| {
            content.contains(&format!("class {class}")) || content.contains(&format!("function {class}")) || content.contains(&format!("{class} ="))
        });
        if defined {
            continue;
        }
        for (name, content) in files {
            let base = name.rsplit('/').next().unwrap_or(name);
            let Some(number) = error
                .split(&format!("({base}:"))
                .nth(1)
                .and_then(|after| after.split(')').next())
                .and_then(|n| n.parse::<usize>().ok())
            else {
                continue;
            };
            let current = changed.iter().find(|(n, _)| n == name).map(|(_, c)| c.clone()).unwrap_or_else(|| content.clone());
            let mut lines: Vec<String> = current.lines().map(str::to_string).collect();
            let Some(index) = number.checked_sub(1).filter(|&i| i < lines.len()) else { continue };
            let line = lines[index].trim().to_string();
            // "const calendar = new Calendar(app);" or "new Calendar(app);", whole and on one line.
            let rest = ["const ", "let ", "var "].iter().find_map(|kw| line.strip_prefix(kw)).unwrap_or(&line);
            let (made, constructor) = match rest.split_once('=') {
                Some((name, value)) if !rest.starts_with("new ") => (Some(name.trim().to_string()), value.trim()),
                _ => (None, rest),
            };
            let builds_it = constructor.starts_with(&format!("new {class}(")) && constructor.trim_end_matches(';').ends_with(')');
            if !builds_it || made.as_deref().is_some_and(|m| !m.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')) {
                continue;
            }
            let indent = |l: &str| l[..l.len() - l.trim_start().len()].to_string();
            lines[index] = format!("{}// {line} (GreenCube: {class} is not defined anywhere)", indent(&lines[index]));
            if let Some(made) = made {
                // The calls on it that follow: "calendar.init();".
                for later in lines.iter_mut().skip(index + 1).take(15) {
                    let trimmed = later.trim().to_string();
                    if trimmed.starts_with(&format!("{made}.")) && trimmed.trim_end_matches(';').ends_with(')') {
                        *later = format!("{}// {trimmed}", indent(later));
                    }
                }
            }
            let mut fixed = lines.join("\n");
            if current.ends_with('\n') {
                fixed.push('\n');
            }
            log::info!("{name}: '{class}' is defined nowhere, so the line that builds it is set aside");
            changed.retain(|(n, _)| n != name);
            changed.push((name.clone(), fixed));
        }
    }
    changed
}

/// An "add" written in two scripts: E2B's calendar had addTask in TaskManager and
/// again in Calendar. "Add Task" saved with one, the calendar drew the other's
/// list, and told only "make it appear" the repair rewrote app.js and changed
/// nothing (robot, 2026-11-05). Named, the fix is one call.
fn adding_written_twice(files: &[(String, String)]) -> Option<String> {
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    for (name, content) in files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".js") || name.to_lowercase().ends_with(".mjs")) {
        for line in content.lines() {
            let line = line.trim_start().trim_start_matches("async ").trim_start_matches("function ").trim_start();
            let method: String = line.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let lower = crate::text_safe::lower(&method);
            let rest = line[method.len()..].trim_start();
            // A definition ("addTask(date, text) {"), not a call ("this.addTask(...);").
            if method.len() > 3 && (lower.starts_with("add") || lower.starts_with("create")) && rest.starts_with('(') && line.trim_end().ends_with('{') {
                match seen.iter_mut().find(|(m, _)| *m == method) {
                    Some((_, in_files)) if !in_files.contains(name) => in_files.push(name.clone()),
                    Some(_) => {}
                    None => seen.push((method, vec![name.clone()])),
                }
            }
        }
    }
    let (method, in_files) = seen.into_iter().find(|(_, in_files)| in_files.len() > 1)?;
    Some(format!(
        "{method} is written twice, in {} and in {}: the button saves with one while the page draws the other's list. Make the button call the {method} whose list the page draws.",
        in_files[0], in_files[1]
    ))
}

/// A date saved as text and read back as text: "date.toLocaleDateString is not a
/// function" stopped every button of Qwen's calendar, which kept its tasks in
/// localStorage (JSON has no dates), and two engine repairs failed (robot,
/// 2026-11-05). The value is made a date where a date's method is used on it;
/// `new Date(d)` of a date is the same date, so nothing that worked changes.
fn dates_read_back_as_dates(errors: &[String], files: &[(String, String)]) -> Vec<(String, String)> {
    const DATE_METHODS: &[&str] = &[
        "toLocaleDateString", "toLocaleTimeString", "toLocaleString", "toDateString", "toISOString", "toTimeString",
        "getDate", "getDay", "getMonth", "getFullYear", "getTime", "getHours", "getMinutes",
    ];
    // "date.toLocaleDateString is not a function", "task.date.getTime is not a function".
    let names: Vec<String> = errors
        .iter()
        .filter_map(|error| {
            let call = error.split(" is not a function").next()?.rsplit(' ').next()?;
            let (name, method) = call.rsplit_once('.')?;
            let name = name.trim_start_matches(['(', '"', '\'']);
            (DATE_METHODS.contains(&method) && !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && !name.starts_with("new "))
                .then(|| name.to_string())
        })
        .collect();
    let mut fixed = Vec::new();
    for (file, content) in files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".js") || name.to_lowercase().ends_with(".mjs")) {
        let mut out = content.clone();
        for name in &names {
            for method in DATE_METHODS {
                let call = format!("{name}.{method}(");
                let mut at = 0;
                while let Some(found) = out[at..].find(&call).map(|p| at + p) {
                    let before = out[..found].chars().next_back();
                    let whole = before.is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '$'));
                    if whole {
                        let wrapped = format!("new Date({name}).{method}(");
                        out.replace_range(found..found + call.len(), &wrapped);
                        at = found + wrapped.len();
                    } else {
                        at = found + call.len();
                    }
                }
            }
        }
        if out != *content {
            log::info!("{file}: a date read back as text is made a date again where its date methods are used");
            fixed.push((file.clone(), out));
        }
    }
    fixed
}

/// The page's own complaints as problems for the repair pass: the file the
/// browser named ("… (game.js)"), or else the first script.
/// The module and the name from "The requested module './taskManager.js' does not
/// provide an export named 'TaskManager'": ("taskManager.js", "TaskManager").
fn missing_export(error: &str) -> Option<(String, String)> {
    let after = error.split("requested module '").nth(1)?;
    let module = after.split('\'').next()?.rsplit('/').next()?.to_string();
    let name = error.split("export named '").nth(1)?.split('\'').next()?.to_string();
    (!module.is_empty() && !name.is_empty()).then_some((module, name))
}

/// The names other files import from `file_name`: `import { TaskManager } from './taskManager.js'`.
fn names_imported_from(files: &[(String, String)], file_name: &str) -> Vec<String> {
    let base = file_name.rsplit('/').next().unwrap_or(file_name);
    let mut names: Vec<String> = Vec::new();
    for (_, text) in files {
        for line in text.lines() {
            let line = line.trim();
            if !line.starts_with("import") || !(line.contains(&format!("/{base}'")) || line.contains(&format!("/{base}\""))) {
                continue;
            }
            if let (Some(open), Some(close)) = (line.find('{'), line.find('}')) {
                for name in line[open + 1..close].split(',') {
                    let name = name.trim().split(" as ").next().unwrap_or("").trim().to_string();
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
    }
    names
}

/// Two scripts that are mostly the same lines: one written as a copy of the other.
fn mostly_same_lines(a: &str, b: &str) -> bool {
    let lines = |text: &str| text.lines().map(str::trim).filter(|l| l.len() > 3).map(str::to_string).collect::<Vec<_>>();
    let (la, lb) = (lines(a), lines(b));
    if la.len() < 8 || lb.len() < 8 {
        return false;
    }
    let set: std::collections::HashSet<&String> = lb.iter().collect();
    la.iter().filter(|l| set.contains(l)).count() * 10 >= la.len() * 7
}

fn runtime_problems(errors: &[String], files: &[(String, String)]) -> Vec<crate::code_check::ProjectProblem> {
    let first_script = files
        .iter()
        .map(|(name, _)| name.clone())
        .find(|name| name.to_lowercase().ends_with(".js"))
        .unwrap_or_else(|| "index.html".to_string());
    errors
        .iter()
        .take(4)
        .map(|error| {
            // "(app.js)" or, with the line, "(app.js:42)".
            let named = files.iter().find(|(name, _)| {
                let base = name.rsplit('/').next().unwrap_or(name);
                error.contains(&format!("({base})")) || error.contains(&format!("({base}:"))
            });
            // A dead button: the script that writes it or looks it up, not just the
            // first one. E2B's repair went to another file and "Add Habit" stayed dead.
            let shows_nothing = error.contains("shows nothing new:");
            let dead_button = (error.contains("does nothing:") || shows_nothing).then(|| {
                let button = error.split('"').nth(1).unwrap_or("");
                let id = error.split("(#").nth(1).and_then(|rest| rest.split(')').next()).unwrap_or("");
                let holds = |content: &str, word: &str| !word.is_empty() && content.contains(word);
                files
                    .iter()
                    .filter(|(name, _)| name.to_lowercase().ends_with(".js"))
                    .find(|(_, content)| holds(content, id))
                    .or_else(|| files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".js")).find(|(_, content)| holds(content, button)))
                    .map(|(name, _)| name.clone())
            }).flatten();
            let file_name = dead_button.clone().or_else(|| named.map(|(name, _)| name.clone())).unwrap_or_else(|| first_script.clone());
            if error.starts_with("The request asks for a button") {
                return crate::code_check::ProjectProblem { message: format!("{error}, in {first_script}."), file_name: first_script.clone() };
            }
            // "The requested module './taskManager.js' does not provide an export named
            // 'TaskManager' (calendar.js:1)": the browser names the importing file, but
            // the missing piece belongs in the module. Cube 2B had written taskManager.js
            // as a copy of calendar.js; two repairs went to calendar.js (robot, 13 Nov).
            if let Some((module, name)) = missing_export(error) {
                if let Some((target, content)) = files.iter().find(|(file, _)| file.rsplit('/').next() == Some(module.as_str())) {
                    let copy_of = files
                        .iter()
                        .filter(|(other, _)| other != target && other.to_lowercase().ends_with(".js"))
                        .find(|(_, other)| mostly_same_lines(content, other))
                        .map(|(other, _)| other.rsplit('/').next().unwrap_or(other).to_string());
                    let copied = copy_of.map(|other| format!(" Right now {module} repeats {other} instead of holding its own code."), ).unwrap_or_default();
                    return crate::code_check::ProjectProblem {
                        message: format!("{error}.{copied} Write {module} so that it defines and exports {name} (`export class {name}` or `export function {name}`) with what the other files use from it."),
                        file_name: target.clone(),
                    };
                }
            }
            if shows_nothing {
                let twice = adding_written_twice(files).map(|hint| format!(" {hint}")).unwrap_or_default();
                return crate::code_check::ProjectProblem {
                    message: format!("{error}.{twice} In {file_name}, make what it adds appear on the page: if it saves into one list and the page draws from another, use one list for both and draw the page again after adding."),
                    file_name,
                };
            }
            if error.contains("does nothing:") {
                return crate::code_check::ProjectProblem {
                    message: format!("{error}. No working code answers it. Connect it in {file_name} so that pressing it does what the person asked for."),
                    file_name,
                };
            }
            // The line itself, so the repair is pointed at it: told only the
            // message, E4B left "Assignment to constant variable" as it was
            // (robot, 2026-10-24).
            let failing_line = named.and_then(|(name, content)| {
                let base = name.rsplit('/').next().unwrap_or(name);
                let after = error.split(&format!("({base}:")).nth(1)?;
                let number: usize = after.split(')').next()?.parse().ok()?;
                let line = content.lines().nth(number.checked_sub(1)?)?.trim();
                (!line.is_empty()).then(|| format!(" Line {number} is: {}", line.chars().take(200).collect::<String>()))
            });
            // Why the lookup on that line found nothing, when the page does have it elsewhere:
            // Cube 4B's to-do board searched `.task-count` inside each `.task-list`, the counts
            // sat in the column headers, and two repairs told only the line left it dead
            // (robot, B04, 18 Nov).
            let why = failing_line.as_deref().filter(|_| error.contains("of null") || error.contains("of undefined")).and_then(|line| searched_inside_but_elsewhere(line, files));
            crate::code_check::ProjectProblem {
                message: format!(
                    "When the page was opened, {file_name} failed with: {error}.{}{} Fix the cause.",
                    failing_line.unwrap_or_default(),
                    why.unwrap_or_default()
                ),
                file_name,
            }
        })
        .collect()
}

/// A line that searches inside an element (`list.querySelector('.task-count')`) for a class the
/// page has somewhere else: what to tell the repair.
fn searched_inside_but_elsewhere(line: &str, files: &[(String, String)]) -> Option<String> {
    let at = line.find(".querySelector(")?;
    let searched_in = line[..at].rsplit(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).next().unwrap_or("");
    if searched_in.is_empty() || searched_in == "document" {
        return None;
    }
    let rest = &line[at + ".querySelector(".len()..];
    let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"' | '`'))?;
    let selector = rest[1..].split(quote).next()?;
    let class = selector.strip_prefix('.')?.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')).next()?;
    let on_page = files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".html")).any(|(_, page)| {
        page.match_indices("class=\"").any(|(i, open)| page[i + open.len()..].split('"').next().is_some_and(|list| list.split_whitespace().any(|c| c == class)))
    });
    on_page.then(|| format!(" The page does have .{class} elements, but not inside what {searched_in} holds, so this search finds nothing. Look them up where they are (from document, or from the element around both), or move them inside it."))
}

fn report_runtime_errors(
    app: &AppHandle,
    project_folder: &str,
    files: &[(String, String)],
    emit_events: bool,
    observer: Option<&dyn Fn(ProjectProgressEvent)>,
) {
    let Some(path) = entry_page(project_folder, files) else {
        return;
    };
    let errors = crate::code_smoke::errors_when_opened(app, std::path::Path::new(project_folder), &path);
    if errors.is_empty() {
        return;
    }
    let mut note = String::from("I opened it to check, and the page reported:\n");
    for error in errors.iter().take(4) {
        note.push_str("- ");
        note.push_str(error);
        note.push('\n');
    }
    note.push_str("\nTell me to fix that and I will.\n\n");
    if let Some(observer) = observer {
        observer(ProjectProgressEvent::Note { text: note.clone() });
    }
    if emit_events {
        app.emit("code-gen-note", note.trim()).ok();
    }
}

/// Above this, an existing file is changed rather than written out again.
/// Below it, a whole rewrite is simpler and a small model does it well.
///
/// Was 2,000: a Pong game's 874-character index.html and 878-character
/// style.css were written out whole on every change — about a minute each on
/// a laptop — when neither needed to change at all (2026-09-26). Line edits
/// cost seconds and leave an untouched file untouched.
const EDIT_IN_PLACE_MIN_CHARS: usize = 400;

/// Ask for the lines that change, apply them, and hand back the whole file.
///
/// One retry, because the two things that go wrong — lines quoted that are not
/// in the file, or lines that appear twice — are both things the model can fix
/// immediately when told which block was the problem.
#[allow(clippy::too_many_arguments)]
fn edit_one_file(
    app: &AppHandle,
    loaded_state: &Arc<std::sync::Mutex<Option<crate::commands::LoadedState>>>,
    stop_flag: &Arc<std::sync::atomic::AtomicBool>,
    request: &str,
    coding_model_path: &str,
    plan: &[crate::pro_plan::PlannedFile],
    target: &crate::pro_plan::PlannedFile,
    current: &str,
    completed_files: &[(String, String)],
    existing_project_files: &[(String, String)],
    mut show_budget: usize,
    emit_events: bool,
    observer: Option<&dyn Fn(ProjectProgressEvent)>,
) -> Result<String, String> {
    const MAX_ATTEMPTS: usize = 2;
    let mut extra_instruction = String::new();
    // After a miss the retry shows the file being changed and nothing else:
    // Mellum, editing game.js, quoted lines from index.html, styles.css and
    // manifest.json shown beside it, nothing matched, and every file was
    // written out again (Hector's billiards project, 2026-10-02).
    let mut only_the_target = false;
    for attempt in 0..MAX_ATTEMPTS {
        if stop_flag.load(Ordering::Relaxed) {
            return Err("stopped".to_string());
        }
        let (others_done, others_existing): (&[(String, String)], &[(String, String)]) =
            if only_the_target { (&[], &[]) } else { (completed_files, existing_project_files) };
        let prompt = format!(
            "{}{extra_instruction}",
            build_project_file_edit_prompt(
                request,
                plan,
                target,
                current,
                others_done,
                others_existing,
                show_budget,
            )
        );
        let raw = match run_one_file_generation(
            app,
            loaded_state,
            stop_flag,
            coding_model_path,
            &prompt,
            "edit",
            &format!("Finish the change to {}", target.file_name),
            emit_events,
            observer,
        ) {
            // Too long for the window it has (a 4,096 window under low memory, the floor's
            // 6,000 characters beside the other files): asked again smaller, with only the
            // file being changed, instead of losing the repair (robot, B01, 14 Nov).
            Err(error) if error.contains("Prompt is too long") && attempt + 1 < MAX_ATTEMPTS => {
                log::info!("{}: the change did not fit the window; asked again with less of the file shown", target.file_name);
                show_budget = show_budget * 2 / 3;
                only_the_target = true;
                continue;
            }
            other => other?,
        };
        let edits = crate::code_edit::parse_edits(&raw);
        if !edits.is_empty() {
            remember_engine_words(&target.file_name, &raw);
        }
        if edits.is_empty() {
            // Some models answer with the whole file anyway. That is a correct
            // answer to a different question, and it is still usable when it
            // fits and looks like the file it replaces.
            let candidate = raw.trim();
            if candidate.len() > current.len() / 3
                && validate_generated_file(candidate, &target.language).is_ok()
            {
                return Ok(candidate.to_string());
            }
            extra_instruction = format!(
                "\n\nYour last reply contained no change blocks. Reply with ONLY the blocks, in \
                 the exact format shown, for {}.\n",
                target.file_name
            );
            continue;
        }
        let others: Vec<&str> = completed_files
            .iter()
            .chain(existing_project_files)
            .filter(|(name, _)| *name != target.file_name)
            .map(|(_, content)| content.as_str())
            .collect();
        let (edits, for_other_files) = crate::code_edit::blocks_for_this_file(current, edits, &others);
        if for_other_files > 0 {
            log::info!("{}: left out {for_other_files} change block(s) quoting another file", target.file_name);
        }
        match crate::code_edit::apply_edits(current, &edits) {
            Ok(updated) => match validate_generated_file(&updated, &target.language) {
                Ok(()) => return Ok(updated),
                // A change that leaves the file broken is asked again once, like one that does
                // not match it: app.js lost its whole change to "an unmatched closing brace" on
                // the first try, the page kept its half of the change, and the budget tracker's
                // only button died (robot, B01, 16 Nov).
                Err(error) if attempt + 1 < MAX_ATTEMPTS => {
                    log::info!("{}: the change left the file broken ({error}); asked again", target.file_name);
                    only_the_target = true;
                    extra_instruction = format!(
                        "\n\nYour last change left the file broken: {error}. Write the change again so \
                         the whole file stays complete: close every brace and bracket you open.\n"
                    );
                }
                Err(error) => return Err(format!("the changed file did not look right: {error}")),
            },
            Err(problems) if attempt + 1 < MAX_ATTEMPTS => {
                let listed = problems
                    .iter()
                    .map(|problem| format!("- {}", problem.message()))
                    .collect::<Vec<_>>()
                    .join("\n");
                log::info!("edit blocks did not apply to {}:\n{listed}", target.file_name);
                only_the_target = true;
                extra_instruction = format!(
                    "\n\nYour last change could not be applied:\n{listed}\n\nCopy the lines to \
                     change EXACTLY as they appear in CURRENT CONTENT, including enough \
                     surrounding lines to be unique.\n"
                );
            }
            Err(problems) => {
                return Err(problems
                    .first()
                    .map(|problem| problem.message())
                    .unwrap_or_else(|| "the change did not fit the file".to_string()));
            }
        }
    }
    Err(NO_CHANGE_WRITTEN.to_string())
}

/// A file that only styles the page: when its part of a change fails, nothing stops working.
fn is_style_sheet(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".css", ".scss", ".sass", ".less"].iter().any(|ext| lower.ends_with(ext))
}

/// Every try came back without a change for the file: it may need none.
const NO_CHANGE_WRITTEN: &str = "the model could not produce a change that fits the file";

/// The prompt for changing part of a file. Deliberately short: the format has
/// to survive a 4B model reading it at the end of a long prompt.
fn build_project_file_edit_prompt(
    request: &str,
    plan: &[crate::pro_plan::PlannedFile],
    target: &crate::pro_plan::PlannedFile,
    current: &str,
    completed_files: &[(String, String)],
    existing_project_files: &[(String, String)],
    show_budget: usize,
) -> String {
    let request_head = head_chars(request, 1_200);
    let plan_text = format_project_plan(plan, &target.file_name, 1_200);
    let (reference_budget, per_file_budget) = reference_context_budget();
    let references = project_reference_context(
        completed_files,
        &target.file_name,
        reference_budget / 3,
        per_file_budget / 2,
    );
    let existing_references = project_reference_context(
        existing_project_files,
        &target.file_name,
        300,
        300,
    );
    let shown = crate::code_edit::relevant_sections(
        current,
        &format!("{request_head} {}", target.brief),
        show_budget,
    );
    let references_block = if references.is_empty() {
        String::new()
    } else {
        format!("\nOTHER FILES IN THIS PROJECT:\n{references}\n")
    };
    let existing_block = if existing_references.is_empty() {
        String::new()
    } else {
        format!("\nOTHER FILES ALREADY IN THE FOLDER:\n{existing_references}\n")
    };

    format!(
        "You are changing ONE file in a project. Write only the lines that change.\n\n\
         WHAT THE USER ASKED:\n{request_head}\n\n\
         PROJECT PLAN:\n{plan_text}\n\
         {existing_block}{references_block}\n\
         FILE: {file_name}\n\
         WHAT IT IS FOR: {brief}\n\
         CURRENT CONTENT{extract_note}:\n```{language}\n{shown}\n```\n\n\
         Reply with one or more change blocks, in exactly this format:\n\
         <<<<<<< SEARCH\n\
         the lines exactly as in CURRENT CONTENT\n\
         =======\n\
         what they should become\n\
         >>>>>>> REPLACE\n\n\
         Rules:\n\
         - Copy the SEARCH lines EXACTLY from CURRENT CONTENT, including spacing.\n\
         - Include enough lines that they appear only once in the file.\n\
         - Keep each change small: only what the request needs.\n\
         - Use several blocks if several places change.\n\
         - To ADD something new, leave the SEARCH part empty and put the new code in REPLACE.\n\
         - Never write the whole file, never explain, never use code fences around the blocks.\n\n\
         CHANGES:\n",
        file_name = target.file_name,
        brief = target.brief,
        language = target.language,
        extract_note = if shown.len() < current.len() {
            " (the parts that matter; other lines are marked as not shown)"
        } else {
            ""
        },
    )
}

/// Rewrite the files the project check complained about, once.
///
/// One pass, at most three files: on a CPU laptop each file is about a minute,
/// and a build that keeps "fixing itself" for ten minutes is worse than one
/// that says what is wrong. Anything still broken afterwards is left as it is —
/// the files are still saved, and the person is told plainly.
#[allow(clippy::too_many_arguments)]
fn repair_project_problems(
    app: &AppHandle,
    loaded_state: &Arc<std::sync::Mutex<Option<crate::commands::LoadedState>>>,
    stop_flag: &Arc<std::sync::atomic::AtomicBool>,
    request: &str,
    coding_model_path: &str,
    plan: &[crate::pro_plan::PlannedFile],
    problems: &[crate::code_check::ProjectProblem],
    completed_content: &mut [(String, String)],
    existing_project_context: &[(String, String)],
    emit_events: bool,
    observer: Option<&dyn Fn(ProjectProgressEvent)>,
) {
    const MAX_REPAIRED_FILES: usize = 3;
    let mut repaired = 0usize;
    // The names first, so the list itself can be rewritten as we go.
    let broken: Vec<String> = completed_content
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    for file_name in &broken {
        if repaired >= MAX_REPAIRED_FILES || stop_flag.load(Ordering::Relaxed) {
            break;
        }
        let complaints: Vec<&str> = problems
            .iter()
            .filter(|problem| &problem.file_name == file_name)
            .map(|problem| problem.message.as_str())
            .collect();
        if complaints.is_empty() {
            continue;
        }
        let Some(planned) = plan.iter().find(|entry| &entry.file_name == file_name) else {
            continue;
        };
        let current = completed_content
            .iter()
            .find(|(name, _)| name == file_name)
            .map(|(_, content)| content.clone())
            .unwrap_or_default();
        let others: Vec<(String, String)> = completed_content
            .iter()
            .filter(|(name, _)| name != file_name)
            .cloned()
            .collect();
        // A long file is repaired the way it is edited: by changing the lines
        // that are wrong, never by writing all of it out again.
        if current.len() > EDIT_IN_PLACE_MIN_CHARS {
            let asked = format!(
                "{request}\n\nThese problems must be fixed in {file_name}:\n- {}\n\nEvery name \
                 the file uses must be defined in this file, imported from another file in the \
                 plan, or provided by the browser.",
                complaints.join("\n- ")
            );
            match edit_one_file(
                app,
                loaded_state,
                stop_flag,
                &asked,
                coding_model_path,
                plan,
                planned,
                &current,
                &others,
                existing_project_context,
                project_rewrite_budget_chars(loaded_state),
                emit_events,
                observer,
            ) {
                Ok(updated) => {
                    if let Some(slot) = completed_content
                        .iter_mut()
                        .find(|(name, _)| name == file_name)
                    {
                        slot.1 = updated;
                        repaired += 1;
                    }
                }
                Err(error) => {
                    log::info!("Repair of {file_name} failed ({error}); keeping the original")
                }
            }
            continue;
        }
        let base = build_project_file_prompt(
            request,
            plan,
            planned,
            Some(&current),
            &others,
            existing_project_context,
        );
        let final_prompt = format!(
            "{base}\n\nTHIS FILE DOES NOT WORK WITH THE REST OF THE PROJECT:\n- {}\n\n\
             Rewrite the complete file so that every name it uses is defined — in this file, \
             imported from another file in the plan, or provided by the browser. Do not invent \
             new files. Keep everything that already works.\n",
            complaints.join("\n- ")
        );
        let rewritten = run_one_file_generation(
            app,
            loaded_state,
            stop_flag,
            coding_model_path,
            &final_prompt,
            &planned.language,
            &format!("Finish the corrected file {}", planned.file_name),
            emit_events,
            observer,
        );
        match rewritten {
            Ok(content)
                if validate_generated_file(&content, &planned.language).is_ok()
                    && !content.trim().is_empty() =>
            {
                if let Some(slot) = completed_content
                    .iter_mut()
                    .find(|(name, _)| name == file_name)
                {
                    slot.1 = content;
                    repaired += 1;
                }
            }
            Ok(_) => log::info!("Repair of {file_name} was rejected by validation; keeping the original"),
            Err(error) => log::info!("Repair of {file_name} failed ({error}); keeping the original"),
        }
    }
}

const MAX_AUTONOMOUS_REPAIR_ATTEMPTS: usize = 2;
const MAX_VERIFICATION_LOG_CHARS: usize = 12_000;
const MAX_REPAIR_DIAGNOSTIC_CHARS: usize = 6_000;
const MAX_REPAIR_PROMPT_DIAGNOSTIC_CHARS: usize = 700;

#[derive(Clone, Debug)]
struct RepairableValidationFailure {
    task: String,
    diagnostic: String,
    message: String,
}

#[derive(Clone, Debug)]
enum ValidationCycleOutcome {
    Passed,
    Skipped {
        reason: String,
    },
    RepairableFailure(RepairableValidationFailure),
    Terminal {
        state: ProjectVerificationState,
        cycles: usize,
        task: Option<String>,
        message: String,
    },
}

impl ValidationCycleOutcome {
    fn task(&self) -> Option<String> {
        match self {
            Self::RepairableFailure(failure) => Some(failure.task.clone()),
            Self::Terminal { task, .. } => task.clone(),
            Self::Passed | Self::Skipped { .. } => None,
        }
    }
}

fn sandbox_validation_launch_error(
    cycle: usize,
    task: &str,
    error: String,
    stopped: bool,
    observer: Option<&dyn Fn(ProjectProgressEvent)>,
) -> ValidationCycleOutcome {
    if stopped {
        if let Some(observer) = observer {
            observer(ProjectProgressEvent::VerificationFinished {
                cycle,
                task: task.to_string(),
                success: false,
                code: None,
                stopped: true,
                timed_out: false,
                duration_ms: 0,
                message: error,
            });
        }
        return ValidationCycleOutcome::Terminal {
            state: ProjectVerificationState::Stopped,
            cycles: cycle,
            task: Some(task.to_string()),
            message:
                "Stopped before isolated validation could finish; the last complete project pass remains saved."
                    .to_string(),
        };
    }

    let reason = format!(
        "The project was saved, but isolated validation could not run: {error} No project command \
         ran on the host, no repair was attempted, and this result remains Unverified."
    );
    // A runner/setup failure is not a failing project check. Emit only the
    // skipped event so every consumer keeps this outcome distinct from a
    // command that ran and returned a non-zero status.
    if let Some(observer) = observer {
        observer(ProjectProgressEvent::VerificationSkipped {
            reason: reason.clone(),
        });
    }
    ValidationCycleOutcome::Skipped { reason }
}

enum RepairAttemptOutcome<T> {
    Repaired(T),
    Terminal {
        value: T,
        state: ProjectVerificationState,
        task: Option<String>,
        message: String,
    },
}

struct AutonomousLoopFinish<T> {
    value: T,
    verification: ProjectVerificationSummary,
}

/// Drives the bounded verification policy independently from model and
/// process execution. Keeping this state machine deterministic makes the
/// important guarantees testable: no more than `max_repairs` repair passes,
/// no repair after a late stop, and truthful cycle/attempt accounting.
fn run_bounded_autonomous_loop<T>(
    mut value: T,
    max_repairs: usize,
    mut should_stop: impl FnMut() -> bool,
    mut verify: impl FnMut(&T, usize, usize) -> ValidationCycleOutcome,
    mut repair: impl FnMut(T, &RepairableValidationFailure, usize, usize) -> RepairAttemptOutcome<T>,
) -> AutonomousLoopFinish<T> {
    let max_cycles = max_repairs.saturating_add(1);
    let mut repairs = 0usize;

    for cycle in 1..=max_cycles {
        if should_stop() {
            return AutonomousLoopFinish {
                value,
                verification: ProjectVerificationSummary {
                    state: ProjectVerificationState::Stopped,
                    cycles: cycle.saturating_sub(1),
                    repairs,
                    task: None,
                    message: "Stopped after the last complete project pass was saved.".to_string(),
                },
            };
        }

        let outcome = verify(&value, cycle, max_cycles);
        if let ValidationCycleOutcome::Terminal {
            state: ProjectVerificationState::Stopped,
            cycles,
            task,
            message,
        } = &outcome
        {
            return AutonomousLoopFinish {
                value,
                verification: ProjectVerificationSummary {
                    state: ProjectVerificationState::Stopped,
                    cycles: *cycles,
                    repairs,
                    task: task.clone(),
                    message: message.clone(),
                },
            };
        }
        if should_stop() {
            let cycles = if matches!(&outcome, ValidationCycleOutcome::Skipped { .. }) {
                cycle.saturating_sub(1)
            } else {
                cycle
            };
            return AutonomousLoopFinish {
                value,
                verification: ProjectVerificationSummary {
                    state: ProjectVerificationState::Stopped,
                    cycles,
                    repairs,
                    task: outcome.task(),
                    message:
                        "Stopped after validation; the last complete project pass remains saved."
                            .to_string(),
                },
            };
        }

        match outcome {
            ValidationCycleOutcome::Passed => {
                return AutonomousLoopFinish {
                    value,
                    verification: ProjectVerificationSummary {
                        state: ProjectVerificationState::Passed,
                        cycles: cycle,
                        repairs,
                        task: None,
                        message: format!(
                            "All automatic validation checks passed{}.",
                            if repairs == 0 {
                                String::new()
                            } else {
                                format!(
                                    " after {repairs} repair attempt{}",
                                    if repairs == 1 { "" } else { "s" }
                                )
                            }
                        ),
                    },
                };
            }
            ValidationCycleOutcome::Skipped { reason } => {
                return AutonomousLoopFinish {
                    value,
                    verification: ProjectVerificationSummary {
                        state: ProjectVerificationState::Skipped,
                        cycles: cycle.saturating_sub(1),
                        repairs,
                        task: None,
                        message: reason,
                    },
                };
            }
            ValidationCycleOutcome::Terminal {
                state,
                cycles,
                task,
                message,
            } => {
                return AutonomousLoopFinish {
                    value,
                    verification: ProjectVerificationSummary {
                        state,
                        cycles,
                        repairs,
                        task,
                        message,
                    },
                };
            }
            ValidationCycleOutcome::RepairableFailure(failure) => {
                if repairs >= max_repairs {
                    return AutonomousLoopFinish {
                        value,
                        verification: ProjectVerificationSummary {
                            state: ProjectVerificationState::Failed,
                            cycles: cycle,
                            repairs,
                            task: Some(failure.task),
                            message: format!(
                                "{} The agent used all {max_repairs} repair attempts; the last complete project pass remains saved.",
                                failure.message
                            ),
                        },
                    };
                }

                repairs += 1;
                match repair(value, &failure, repairs, max_repairs) {
                    RepairAttemptOutcome::Repaired(repaired) => value = repaired,
                    RepairAttemptOutcome::Terminal {
                        value: terminal_value,
                        state,
                        task,
                        message,
                    } => {
                        return AutonomousLoopFinish {
                            value: terminal_value,
                            verification: ProjectVerificationSummary {
                                state,
                                cycles: cycle,
                                repairs,
                                task,
                                message,
                            },
                        };
                    }
                }
            }
        }
    }

    unreachable!("bounded verification loop always returns")
}

fn merge_changed_files(target: &mut Vec<String>, incoming: &[String]) {
    for file_name in incoming {
        if !target
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(file_name))
        {
            target.push(file_name.clone());
        }
    }
}

fn validation_log(result: &crate::code_runtime::CodingAgentValidationResult) -> String {
    let mut sections = Vec::new();
    if !result.stdout.trim().is_empty() {
        sections.push(format!("STDOUT\n{}", result.stdout.trim()));
    }
    if !result.stderr.trim().is_empty() {
        sections.push(format!("STDERR\n{}", result.stderr.trim()));
    }
    if sections.is_empty() {
        sections.push(result.message.clone());
    }
    let combined = sections.join("\n\n");
    tail_chars(&combined, MAX_VERIFICATION_LOG_CHARS)
}

fn build_autonomous_repair_prompt(
    original_request: &str,
    failed_task: &str,
    diagnostic: &str,
    attempt: usize,
) -> String {
    // Project planning and whole-file update prompts intentionally cap their
    // request sections. Put the actionable error first and keep it compact so
    // both the planner and each repair file actually see it.
    let diagnostic = tail_chars(diagnostic, MAX_REPAIR_PROMPT_DIAGNOSTIC_CHARS);
    let request = head_chars(original_request, 700);
    format!(
        "AUTONOMOUS VALIDATION REPAIR\n\
         FAILED TASK: {failed_task}\n\
         REPAIR ATTEMPT: {attempt} of {MAX_AUTONOMOUS_REPAIR_ATTEMPTS}\n\
         Fix the implementation rather than hiding the failure. Do not delete, skip, weaken, or \
         rewrite tests. Do not disable type checking, validation, or build steps, and do not change \
         package scripts or tool configuration merely to suppress the error.\n\
         DIAGNOSTIC (most relevant tail):\n{diagnostic}\n\n\
         ORIGINAL FEATURE TO PRESERVE:\n{request}\n\n\
         Inspect the current project and make the smallest complete, production-quality multi-file \
         correction. Preserve unrelated behavior and finish every file you modify."
    )
}

fn finish_agent_project(
    mut result: ProjectGenerationResult,
    files_changed: Vec<String>,
    verification: ProjectVerificationSummary,
) -> ProjectGenerationResult {
    result.files_changed = files_changed;
    result.verification = Some(verification);
    result
}

/// The AI someone picked for this build, when it is still on disk.
///
/// A pick can outlive its file (removed in Settings, a half-finished
/// download), and building on the automatic choice beats refusing to build,
/// the same rule chat follows in `current_auto_model_info`.
fn chosen_build_model_path(model_id: Option<&str>) -> Option<String> {
    let id = model_id.map(str::trim).filter(|id| !id.is_empty())?;
    let entry = crate::models::MODELS.iter().find(|m| m.id == id);
    let path = entry.and_then(crate::models::installed_path);
    if path.is_none() {
        log::info!("Build model {id} is not installed; using the automatic choice");
    }
    path.map(|path| path.to_string_lossy().to_string())
}

/// A picked AI does the whole build: it plans the files and writes them.
/// Mixing it with the automatic planner would make the pick only half true,
/// and the picker says which AI builds this, not which one helps.
fn build_model_paths(
    chosen: Option<String>,
    automatic_planning: String,
    automatic_coding: String,
) -> (String, String) {
    match chosen {
        Some(path) => (path.clone(), path),
        None => (automatic_planning, automatic_coding),
    }
}

struct AgentProjectLoopState {
    result: ProjectGenerationResult,
    files_changed: Vec<String>,
}

/// Runs the same full-project planner and transactional multi-file writer used
/// by the Code tab, followed by a bounded autonomous verification-and-repair
/// loop. Telegram and Code-tab coding agents call this only after acquiring
/// the shared FIFO lease and only against a backend-provisioned workspace.
pub(crate) fn run_coding_agent_project(
    app: &AppHandle,
    prompt: &str,
    project_folder: &str,
    allow_isolated_validation: bool,
    model_id: Option<&str>,
    build_mode: crate::code_review::BuildMode,
    stop_flag: &Arc<std::sync::atomic::AtomicBool>,
    observer: Option<&dyn Fn(ProjectProgressEvent)>,
) -> Result<ProjectGenerationResult, String> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err("Describe the coding task first.".to_string());
    }
    if project_folder.trim().is_empty() {
        return Err("This coding agent does not have a workspace yet.".to_string());
    }

    let state = app.state::<AppState>();
    // Code is using the engine for the whole build: a chat message waits its
    // turn ("Waiting for Code to finish…") instead of swapping the engine out
    // between two of the build's steps. Only the old workspace raised this
    // flag; the Code tab's builds did not (2026-10-18 night).
    let code_gen_active = state.code_gen_active.clone();
    code_gen_active.store(true, Ordering::SeqCst);
    let _code_busy = GenerationGuard(code_gen_active);
    let (auto_model_path, _, auto_reasoning_model_path, _) =
        crate::commands::current_auto_model_info(&state);
    let (auto_coding_model_path, _) = crate::hardware::find_coding_model().unwrap_or_else(|| {
        (
            state.coding_model_path.clone(),
            state.coding_model_name.clone(),
        )
    });
    let planning_model_path = if auto_reasoning_model_path.is_empty() {
        auto_model_path.clone()
    } else {
        auto_reasoning_model_path
    };
    let coding_model_path = if auto_coding_model_path.is_empty() {
        auto_model_path
    } else {
        auto_coding_model_path
    };
    let (planning_model_path, coding_model_path) = build_model_paths(
        chosen_build_model_path(model_id),
        planning_model_path,
        coding_model_path,
    );
    if planning_model_path.is_empty() || coding_model_path.is_empty() {
        return Err("No local model is installed. Download one in Settings first.".to_string());
    }

    let loaded_state = state.loaded.clone();
    let existing_files = crate::code_project::list_code_project_files(project_folder.to_string())?;
    let result = run_planned_project(
        app,
        &loaded_state,
        stop_flag,
        prompt,
        project_folder,
        &existing_files,
        &planning_model_path,
        &coding_model_path,
        false,
        false,
        build_mode,
        observer,
    )?;
    // Only Auto goes on to check and repair: Plan wrote nothing, and Manual's
    // files are not on disk until they are accepted.
    if build_mode != crate::code_review::BuildMode::Auto {
        return Ok(result);
    }
    let initial = AgentProjectLoopState {
        files_changed: result.files_changed.clone(),
        result,
    };
    let finish = run_bounded_autonomous_loop(
        initial,
        MAX_AUTONOMOUS_REPAIR_ATTEMPTS,
        || stop_flag.load(Ordering::Relaxed),
        |_, cycle, max_cycles| {
            if !allow_isolated_validation {
                let reason = "Automatic isolated verification is disabled for this coding agent. Enable it in the coding-agent setup to run build/test checks in a container."
                    .to_string();
                if let Some(observer) = observer {
                    observer(ProjectProgressEvent::VerificationSkipped {
                        reason: reason.clone(),
                    });
                }
                return ValidationCycleOutcome::Skipped { reason };
            }
            let sandbox = crate::code_sandbox::status();
            if !sandbox.available {
                let reason = format!(
                    "{} No project command was run on the host; this result remains Unverified.",
                    sandbox.message
                );
                if let Some(observer) = observer {
                    observer(ProjectProgressEvent::VerificationSkipped {
                        reason: reason.clone(),
                    });
                }
                return ValidationCycleOutcome::Skipped { reason };
            }
            let validation_plan = match crate::code_runtime::detect_coding_agent_validation_tasks(
                project_folder,
            ) {
                Ok(plan) => plan,
                Err(error) => {
                    return ValidationCycleOutcome::Terminal {
                            state: ProjectVerificationState::Failed,
                            cycles: cycle.saturating_sub(1),
                            task: None,
                            message: format!(
                                "The project was saved, but its validation plan could not be inspected: {error}"
                            ),
                        };
                }
            };
            if validation_plan.tasks.is_empty() {
                let reason = validation_plan.skipped_reason.unwrap_or_else(|| {
                    "No safe automatic validation task is available for this project.".to_string()
                });
                if let Some(observer) = observer {
                    observer(ProjectProgressEvent::VerificationSkipped {
                        reason: reason.clone(),
                    });
                }
                return ValidationCycleOutcome::Skipped { reason };
            }

            for selected in validation_plan.tasks {
                if let Some(observer) = observer {
                    observer(ProjectProgressEvent::VerificationStarted {
                        cycle,
                        max_cycles,
                        task: selected.task.clone(),
                        command: selected.command.clone(),
                    });
                }
                let selected_task = selected.task.clone();
                let output_observer = |output: crate::code_runtime::CodingAgentValidationOutput| {
                    if let Some(observer) = observer {
                        observer(ProjectProgressEvent::VerificationOutput {
                            cycle,
                            task: selected_task.clone(),
                            stream: output.stream,
                            chunk: output.chunk,
                        });
                    }
                };
                let validation = match crate::code_runtime::run_coding_agent_validation_task(
                    project_folder,
                    &selected,
                    stop_flag.as_ref(),
                    Some(&output_observer),
                ) {
                    Ok(validation) => validation,
                    Err(error) => {
                        let stopped = stop_flag.load(Ordering::Relaxed);
                        return sandbox_validation_launch_error(
                            cycle,
                            &selected.task,
                            error,
                            stopped,
                            observer,
                        );
                    }
                };
                if let Some(observer) = observer {
                    observer(ProjectProgressEvent::VerificationFinished {
                        cycle,
                        task: validation.task.clone(),
                        success: validation.success,
                        code: validation.code,
                        stopped: validation.stopped,
                        timed_out: validation.timed_out,
                        duration_ms: validation.duration_ms,
                        message: validation.message.clone(),
                    });
                }
                if validation.stopped {
                    return ValidationCycleOutcome::Terminal {
                        state: ProjectVerificationState::Stopped,
                        cycles: cycle,
                        task: Some(validation.task),
                        message:
                            "Stopped during validation; the last complete project pass remains saved."
                                .to_string(),
                    };
                }
                if validation.timed_out {
                    return ValidationCycleOutcome::Terminal {
                        state: ProjectVerificationState::Failed,
                        cycles: cycle,
                        task: Some(validation.task),
                        message: format!(
                            "{} The last complete project pass remains saved for inspection.",
                            validation.message
                        ),
                    };
                }
                if !validation.success {
                    return ValidationCycleOutcome::RepairableFailure(
                        RepairableValidationFailure {
                            task: validation.task.clone(),
                            diagnostic: validation_log(&validation),
                            message: validation.message,
                        },
                    );
                }
            }

            ValidationCycleOutcome::Passed
        },
        |mut current, failure, attempt, max_attempts| {
            let repair_prompt =
                build_autonomous_repair_prompt(prompt, &failure.task, &failure.diagnostic, attempt);
            if let Some(observer) = observer {
                observer(ProjectProgressEvent::RepairStarted {
                    attempt,
                    max_attempts,
                    failed_task: failure.task.clone(),
                    diagnostic: tail_chars(&failure.diagnostic, MAX_REPAIR_DIAGNOSTIC_CHARS),
                });
            }
            let repair_files = match crate::code_project::list_code_project_files(
                project_folder.to_string(),
            ) {
                Ok(files) => files,
                Err(error) => {
                    return RepairAttemptOutcome::Terminal {
                        value: current,
                        state: ProjectVerificationState::Failed,
                        task: Some(failure.task.clone()),
                        message: format!(
                            "Validation failed and the saved project could not be inspected for repair: {error}"
                        ),
                    };
                }
            };
            match run_planned_project(
                app,
                &loaded_state,
                stop_flag,
                &repair_prompt,
                project_folder,
                &repair_files,
                &planning_model_path,
                &coding_model_path,
                true,
                false,
                crate::code_review::BuildMode::Auto,
                observer,
            ) {
                Ok(repaired) => {
                    merge_changed_files(&mut current.files_changed, &repaired.files_changed);
                    current.result = repaired;
                    RepairAttemptOutcome::Repaired(current)
                }
                Err(error) => {
                    let stopped = stop_flag.load(Ordering::Relaxed);
                    RepairAttemptOutcome::Terminal {
                        value: current,
                        state: if stopped {
                            ProjectVerificationState::Stopped
                        } else {
                            ProjectVerificationState::Failed
                        },
                        task: Some(failure.task.clone()),
                        message: if stopped {
                            "Stopped during repair; the last complete project pass remains saved."
                                .to_string()
                        } else {
                            format!(
                                "Validation failed and the repair pass could not finish: {error} The last complete project pass remains saved."
                            )
                        },
                    }
                }
            }
        },
    );
    let AutonomousLoopFinish {
        value: AgentProjectLoopState {
            result,
            files_changed,
        },
        verification,
    } = finish;
    Ok(finish_agent_project(result, files_changed, verification))
}

#[tauri::command]
pub fn generate_code(
    mode: String,
    prompt: String,
    project_folder: String,
    file_name: Option<String>,
    template_id: Option<String>,
    // "manual" (default), "auto" or "plan". See `code_review`.
    build_mode: Option<String>,
    state: State<AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let build_mode = crate::code_review::BuildMode::parse(build_mode.as_deref());
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("Describe what you want before generating.".to_string());
    }
    if project_folder.trim().is_empty() {
        return Err("Choose a project folder first.".to_string());
    }

    // Atomic check-and-set: only one generation is allowed in flight at a
    // time, enforced server-side (see `GenerationGuard`'s doc comment for
    // why the client-side gate alone isn't enough). A second call while one
    // is active gets a clean, immediate error instead of silently queuing.
    if state.code_gen_active.swap(true, Ordering::SeqCst) {
        return Err(
            "A generation is already in progress — stop it first, or wait for it to finish."
                .to_string(),
        );
    }

    state.code_gen_stop.store(false, Ordering::Relaxed);

    // Resolve model paths for planning and execution up front, before
    // spawning — `state: State<AppState>` only lives for this call, not the
    // spawned thread. Planning prefers this app's "reasoning" slot (a
    // bigger, more general model); execution prefers the "coding" slot (a
    // model specialized for actually writing code) — each falls back to the
    // ordinary active model when the specialized one isn't configured, so
    // this always works, it just doesn't get the two-model benefit until a
    // second model is installed.
    let (auto_model_path, _, auto_reasoning_model_path, _) =
        crate::commands::current_auto_model_info(&state);
    let (auto_coding_model_path, _) = crate::hardware::find_coding_model().unwrap_or_else(|| {
        (
            state.coding_model_path.clone(),
            state.coding_model_name.clone(),
        )
    });
    let planning_model_path = if auto_reasoning_model_path.is_empty() {
        auto_model_path.clone()
    } else {
        auto_reasoning_model_path
    };
    let coding_model_path = if auto_coding_model_path.is_empty() {
        auto_model_path.clone()
    } else {
        auto_coding_model_path
    };

    let loaded_state = state.loaded.clone();
    let code_gen_active = state.code_gen_active.clone();
    let stop_flag = state.code_gen_stop.clone();
    let coordinator = state.work_queue.clone();
    let ticket_id = uuid::Uuid::new_v4().to_string();
    let queue_snapshot = match crate::work_queue::enqueue_with_event(
        &app,
        &coordinator,
        ticket_id.clone(),
        "code",
        "code-workspace",
        "Code workspace",
        prompt.chars().take(140).collect::<String>(),
    ) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            state.code_gen_active.store(false, Ordering::SeqCst);
            return Err(error);
        }
    };
    let waiting = queue_snapshot
        .items
        .iter()
        .find(|item| item.id == ticket_id)
        .is_some_and(|item| item.runtime_state == crate::work_queue::WorkRuntimeState::Waiting);
    let app_thread = app.clone();
    reset_generation_progress(if waiting { "waiting" } else { "starting" });

    // The actual generation work happens on its own OS thread, not inline in
    // this command function. A plain `#[tauri::command]` runs synchronously
    // on the webview's shared IPC dispatch thread — so a multi-minute,
    // CPU-bound generation loop sitting directly in this function body would
    // block that ONE thread for its entire duration, and with it, every
    // other command for this webview, including `stop_code_generation`
    // itself. That's not a latency quirk, it's why Stop could take minutes
    // to even begin running: it was queued behind this function on the same
    // thread and literally could not start until this one returned. This
    // mirrors the same `std::thread::spawn` pattern `send_message_streaming`
    // already uses for chat generation, for the same reason.
    std::thread::spawn(move || {
        // Words from an earlier build that stopped halfway must not turn up here.
        let _ = take_engine_notes();
        let _generation_guard = GenerationGuard(code_gen_active);
        match coordinator.wait_for_turn(&ticket_id, Some(stop_flag.as_ref())) {
            Ok(crate::work_queue::WaitForTurnOutcome::Acquired) => {}
            _ => {
                crate::work_queue::emit_snapshot(&app_thread, &coordinator);
                app_thread
                    .emit(
                        "code-gen-error",
                        "Code generation was cancelled while waiting in the shared queue.",
                    )
                    .ok();
                return;
            }
        }
        let _queue_guard = QueueGenerationGuard {
            app: app_thread.clone(),
            coordinator: coordinator.clone(),
            ticket_id,
        };
        reset_generation_progress("starting");

        // Resolve WHICH file this touches before generating anything. Explicit
        // "edit" mode (the inline "Ask AI to change this file" bar) already
        // knows its target. "create" mode — the main prompt box — checks the
        // project's existing files first: a match means this is really an
        // edit to a page that already exists, so "find or create" folds into
        // one code path instead of two.
        let existing_files = crate::code_project::list_code_project_files(project_folder.clone())
            .unwrap_or_default();

        // The main agent prompt is project-scoped for both new and existing
        // folders. This is what lets one request create or update package
        // manifests, nested source modules, styles, tests, and multiple pages
        // together instead of guessing one filename from a substring.
        if mode != "edit" || build_mode == crate::code_review::BuildMode::Plan {
            match run_planned_project(
                &app_thread,
                &loaded_state,
                &stop_flag,
                &prompt,
                &project_folder,
                &existing_files,
                &planning_model_path,
                &coding_model_path,
                false,
                true,
                build_mode,
                None,
            ) {
                Ok(result) => {
                    let action = if build_mode == crate::code_review::BuildMode::Plan {
                        "plan"
                    } else if result.pending_review.is_some() {
                        "review"
                    } else {
                        "project"
                    };
                    app_thread
                        .emit(
                            "code-gen-done",
                            CodeGenDoneEvent {
                                // Plan mode writes no file: the plan in words is the content.
                                content: if build_mode == crate::code_review::BuildMode::Plan {
                                    result.plan_explanation.clone().unwrap_or_default()
                                } else {
                                    result.last_content
                                },
                                file_name: result.last_file_name.clone(),
                                action,
                                language: crate::code_project::language_for(&result.last_file_name),
                                detected_template: None,
                                files_changed: result.files_changed,
                                plan: planned_file_infos(&result.plan),
                                pending_review: result.pending_review,
                                notes: take_engine_notes(),
                            },
                        )
                        .ok();
                }
                Err(error) => {
                    app_thread.emit("code-gen-error", error).ok();
                }
            }
            return;
        }
        let editing_existing = if mode == "edit" {
            file_name.clone()
        } else {
            resolve_existing_file_match(&prompt.to_lowercase(), &existing_files)
        };

        let (
            final_prompt,
            mut target_file_name,
            mut suggested_language,
            detected_template,
            is_new_file,
            model_path,
            expected_original_content,
        ) = if let Some(edit_name) = editing_existing {
            let existing_content = match crate::code_project::read_code_project_file(
                project_folder.clone(),
                edit_name.clone(),
            ) {
                Ok(content) => content,
                Err(e) => {
                    app_thread.emit("code-gen-error", e).ok();
                    return;
                }
            };
            if existing_content.len() > MAX_EDIT_INPUT_CHARS {
                app_thread
                        .emit(
                            "code-gen-error",
                            "This file is too large for AI-assisted editing — edit it by hand, or split it into smaller files.".to_string(),
                        )
                        .ok();
                return;
            }
            let language = crate::code_project::language_for(&edit_name);
            (
                build_edit_prompt(&existing_content, &language, &prompt),
                edit_name,
                language,
                None,
                false,
                coding_model_path,
                Some(existing_content),
            )
        } else {
            // Brand-new file. No manual picker — the blueprint is
            // inferred from what was actually asked for, defaulting to
            // a generic webpage rather than freeform generation unless
            // the prompt clearly isn't asking for a page at all (see
            // `detect_blueprint_or_default`'s doc comment).
            let prompt_lower = crate::text_safe::lower(&prompt);
            let blueprint = code_templates::find_blueprint(template_id.as_deref())
                .or_else(|| code_templates::detect_blueprint_or_default(&prompt_lower));
            let theme = blueprint.map(|_| code_templates::find_theme(&prompt_lower));
            let pair = blueprint.zip(theme);
            // The first page in a brand-new project becomes its
            // `index.html` regardless of which blueprint matched — that's
            // what makes the folder actually work as a website (browsers
            // load it automatically) rather than a loose HTML file with
            // whatever name its blueprint happened to default to.
            // Anything after the first keeps its own descriptive name.
            let preferred_name = if existing_files.is_empty() && blueprint.is_some() {
                "index.html".to_string()
            } else {
                blueprint
                    .map(|b| b.default_filename.to_string())
                    .unwrap_or_else(|| "untitled.txt".to_string())
            };
            let unique_name =
                crate::code_project::unique_file_name(&project_folder, &preferred_name);
            (
                build_create_prompt(&prompt, pair),
                unique_name,
                blueprint
                    .map(|_| "html".to_string())
                    .unwrap_or_else(|| "text".to_string()),
                pair.map(|(b, t)| format!("{} · {} theme", b.label, t.label)),
                true,
                coding_model_path,
                None,
            )
        };

        let final_content = match run_one_file_generation(
            &app_thread,
            &loaded_state,
            &stop_flag,
            &model_path,
            &final_prompt,
            &suggested_language,
            &format!(
                "Finish the complete {} file {} for the user's requested change.",
                suggested_language, target_file_name
            ),
            true,
            None,
        ) {
            Ok(content) => content,
            Err(error) => {
                app_thread.emit("code-gen-error", error).ok();
                return;
            }
        };

        // No blueprint matched the prompt (deliberately, for a genuinely
        // non-webpage request — see `detect_blueprint_or_default`), so the
        // new file defaulted to a plain ".txt" name — but the model may well
        // have written HTML anyway, since a person's own wording doesn't
        // always contain a signal this app's heuristics catch. Sniff the
        // real output rather than trusting only the keyword list, so a
        // request that slips past both `detect_blueprint_or_default` and
        // the non-webpage signals still lands as `.html` if that's what it
        // actually is.
        if is_new_file && suggested_language == "text" {
            let head: String = final_content
                .trim_start()
                .chars()
                .take(300)
                .collect::<String>()
                .to_lowercase();
            if head.starts_with("<!doctype") || head.contains("<html") {
                let preferred = target_file_name
                    .strip_suffix(".txt")
                    .map(|stem| format!("{stem}.html"))
                    .unwrap_or_else(|| "page.html".to_string());
                target_file_name =
                    crate::code_project::unique_file_name(&project_folder, &preferred);
                suggested_language = "html".to_string();
            }
        }

        if let Err(error) = validate_generated_file(&final_content, &suggested_language) {
            app_thread.emit("code-gen-error", error).ok();
            return;
        }

        let generated_files = vec![(target_file_name.clone(), final_content.clone())];
        let expected_originals = vec![(target_file_name.clone(), expected_original_content)];
        let pending_review = if build_mode == crate::code_review::BuildMode::Manual {
            match crate::code_review::stage(&project_folder, &generated_files, &expected_originals) {
                Ok(summary) => Some(summary),
                Err(error) => {
                    app_thread.emit("code-gen-error", error).ok();
                    return;
                }
            }
        } else {
            if let Err(error) = crate::code_project::write_code_project_files_transactional_checked(
                &project_folder,
                &generated_files,
                &expected_originals,
            ) {
                app_thread.emit("code-gen-error", error).ok();
                return;
            }
            None
        };

        app_thread
            .emit(
                "code-gen-done",
                CodeGenDoneEvent {
                    content: final_content,
                    file_name: target_file_name.clone(),
                    action: if pending_review.is_some() {
                        "review"
                    } else if is_new_file {
                        "created"
                    } else {
                        "edited"
                    },
                    language: suggested_language,
                    detected_template,
                    files_changed: if pending_review.is_some() { Vec::new() } else { vec![target_file_name] },
                    plan: Vec::new(),
                    pending_review,
                    notes: take_engine_notes(),
                },
            )
            .ok();
    });

    Ok(())
}

fn planned_file_infos(plan: &[crate::pro_plan::PlannedFile]) -> Vec<PlannedFileInfo> {
    plan.iter()
        .map(|file| PlannedFileInfo {
            file_name: file.file_name.clone(),
            language: file.language.clone(),
            brief: file.brief.clone(),
        })
        .collect()
}

#[tauri::command]
pub fn stop_code_generation(state: State<AppState>) -> Result<(), String> {
    state.code_gen_stop.store(true, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod declared_twice_tests {
    use super::redeclared_names_fixed;

    #[test]
    fn a_name_declared_twice_is_declared_once() {
        let same = "const box = get('a');\nconst other = 1;\nconst box = get('a');\nbox.go();\n".to_string();
        let errors = vec!["Identifier 'box' has already been declared (app.js:3)".to_string()];
        let fixed = redeclared_names_fixed(&errors, &[("app.js".to_string(), same)]);
        assert_eq!(fixed[0].1, "const box = get('a');\nconst other = 1;\nbox.go();\n");
        let differ = "const n = 1;\nconst n = 2;\n".to_string();
        let errors = vec!["Identifier 'n' has already been declared (app.js:2)".to_string()];
        let fixed = redeclared_names_fixed(&errors, &[("app.js".to_string(), differ)]);
        assert_eq!(fixed[0].1, "let n = 1;\nn = 2;\n");
    }

    #[test]
    fn the_same_name_in_two_scopes_is_left_alone() {
        let scoped = "const n = 1;\nfunction f() {\n  const n = 2;\n}\n".to_string();
        let errors = vec!["Identifier 'n' has already been declared (app.js:3)".to_string()];
        assert!(redeclared_names_fixed(&errors, &[("app.js".to_string(), scoped)]).is_empty());
    }

    #[test]
    fn every_name_a_restarted_file_declares_twice_goes_in_one_pass() {
        let restarted = "let items = [];\nconst list = get('l');\nfunction draw() {\n  const list = 1;\n}\nlet items = [];\nconst list = get('l');\nconst total = 0;\n".to_string();
        let errors = vec!["Identifier 'items' has already been declared (app.js:6)".to_string()];
        let fixed = redeclared_names_fixed(&errors, &[("app.js".to_string(), restarted)]);
        assert_eq!(fixed[0].1, "let items = [];\nconst list = get('l');\nfunction draw() {\n  const list = 1;\n}\nconst total = 0;\n");
    }

    /// Cube 4B's prioridad.js repeated script.js's top-level key (robot, B04, 18 Nov).
    #[test]
    fn a_name_another_script_on_the_page_declares_is_not_declared_again() {
        let script = "const STORAGE_KEY = 'kanbanTasks';\nlet tasks = [];\n".to_string();
        let same = "const STORAGE_KEY = 'kanbanTasks';\nfunction sortByPriority() {}\n".to_string();
        let errors = vec!["Uncaught SyntaxError: Identifier 'STORAGE_KEY' has already been declared (prioridad.js:1)".to_string()];
        let fixed = redeclared_names_fixed(&errors, &[("script.js".to_string(), script.clone()), ("prioridad.js".to_string(), same)]);
        assert_eq!(fixed, vec![("prioridad.js".to_string(), "function sortByPriority() {}\n".to_string())]);
        let other_value = "const STORAGE_KEY = 'prioTasks';\nfunction sortByPriority() {}\n".to_string();
        let fixed = redeclared_names_fixed(&errors, &[("script.js".to_string(), script), ("prioridad.js".to_string(), other_value)]);
        assert!(fixed.iter().any(|(f, c)| f == "prioridad.js" && c.starts_with("STORAGE_KEY = 'prioTasks';")), "{fixed:?}");
        assert!(fixed.iter().any(|(f, c)| f == "script.js" && c.starts_with("let STORAGE_KEY")), "{fixed:?}");
    }
}

#[cfg(test)]
mod missing_picture_tests {
    use super::missing_pictures_filled;

    #[test]
    fn a_picture_nothing_made_gets_the_stand_in_at_the_right_depth() {
        let mut files = vec![
            ("index.html".to_string(), r#"<img src="shirt.jpg"><img src='https://x.io/a.png'><img src="logo.svg">"#.to_string()),
            ("logo.svg".to_string(), "<svg/>".to_string()),
            ("pages/shop.html".to_string(), r#"<img src="../hat.png?v=2"><img src="kept.png">"#.to_string()),
            ("style.css".to_string(), "a{background:url(hero.jpg) center} b{background:url('data:image/png;base64,AA')}".to_string()),
            ("script.js".to_string(), "x.innerHTML = `<img src=\"${item.image}\">`; const s = 'plain text';".to_string()),
        ];
        let filled = missing_pictures_filled(&mut files, |path| path == "pages/kept.png");
        assert_eq!(filled, 3);
        assert_eq!(files[0].1, r#"<img src="no-picture.svg"><img src='https://x.io/a.png'><img src="logo.svg">"#);
        assert_eq!(files[2].1, r#"<img src="../no-picture.svg"><img src="kept.png">"#);
        assert!(files[3].1.starts_with("a{background:url(no-picture.svg) center}"));
        assert!(files[3].1.contains("data:image/png;base64,AA"));
        assert!(files[4].1.contains("${item.image}"));
        assert!(files.iter().any(|(name, content)| name == "no-picture.svg" && content.contains("<rect")));
    }

    #[test]
    fn nothing_missing_changes_nothing() {
        let page = r#"<img src="a.png"><p>src= is a word here</p>"#.to_string();
        let mut files = vec![("index.html".to_string(), page.clone())];
        assert_eq!(missing_pictures_filled(&mut files, |_| true), 0);
        assert_eq!(files, vec![("index.html".to_string(), page)]);
    }
}

/// A continuation round (`piece`) that began the file again instead of going on from where
/// `before` was cut: it opens with a line from the file's first lines. When it catches up
/// with the cut (the last line written before it appears again), the file is `before` and
/// only what comes after that line; when it never does, it is a whole new file and stands
/// alone (the first was cut short anyway). None when the round really went on.
fn restarted_continuation_stitched(before: &str, piece: &str) -> Option<String> {
    let meaningful = |text: &str| -> Vec<String> {
        text.lines().map(|l| l.trim().to_string()).filter(|l| l.chars().count() >= 12 && !l.starts_with("```")).collect()
    };
    let opening = meaningful(piece);
    let first = opening.first()?;
    let start: Vec<String> = meaningful(before).into_iter().take(15).collect();
    if !start.contains(first) {
        return None;
    }
    // The line being written at the cut is unfinished: the last whole one before it.
    let lines: Vec<&str> = before.lines().collect();
    let last_whole = lines.iter().rev().skip(1).map(|l| l.trim()).find(|l| l.chars().count() >= 12 && !l.starts_with("```"));
    if let Some(last) = last_whole {
        let piece_lines: Vec<&str> = piece.lines().collect();
        if let Some(at) = piece_lines.iter().rposition(|l| l.trim() == last) {
            let kept_before = match before.rfind(last) {
                Some(end) => &before[..end + last.len()],
                None => before,
            };
            let rest = piece_lines[at + 1..].join("\n");
            return Some(format!("{kept_before}\n{rest}"));
        }
    }
    Some(piece.to_string())
}

/// `content` with each of `names` exported, adding `export` to a top-level `class`,
/// `function` or `const`/`let`/`var` that defines one without it. None when a name is
/// neither exported nor defined at the top level.
fn with_names_exported(content: &str, names: &[String]) -> Option<String> {
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    let exported_in_braces = |lines: &[String], name: &str| {
        lines.iter().any(|l| {
            let t = l.trim_start();
            t.starts_with("export {") && t.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).any(|w| w == name)
        })
    };
    for name in names {
        let defines = |t: &str| {
            ["class ", "function ", "async function ", "const ", "let ", "var "].iter().any(|kw| {
                t.strip_prefix(kw).is_some_and(|rest| {
                    let rest = rest.trim_start_matches('*').trim_start();
                    rest.starts_with(name.as_str()) && !rest[name.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$')
                })
            })
        };
        if lines.iter().any(|l| l.starts_with("export ") && defines(l["export ".len()..].trim_start())) || exported_in_braces(&lines, name) {
            continue;
        }
        let at = lines.iter().position(|l| defines(l))?;
        lines[at] = format!("export {}", lines[at]);
    }
    let mut out = lines.join("\n");
    if content.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_inside_an_element_for_a_class_kept_elsewhere_is_explained() {
        let page = r#"<h2>Por Hacer (<span class="task-count">0</span>)</h2><ul class="task-list" data-status="todo"></ul>"#;
        let files = vec![("index.html".to_string(), page.to_string())];
        let why = searched_inside_but_elsewhere("listElement.querySelector('.task-count').textContent = count;", &files).unwrap();
        assert!(why.contains(".task-count") && why.contains("listElement"), "{why}");
        assert!(searched_inside_but_elsewhere("document.querySelector('.task-count').textContent = 1;", &files).is_none(), "a page-wide search");
        assert!(searched_inside_but_elsewhere("card.querySelector('.missing').textContent = 1;", &files).is_none(), "not on the page at all: the other check says so");
    }

    #[test]
    fn a_file_holding_edit_markers_is_never_written() {
        assert!(validate_generated_file("<<<<<<< SEARCH\nlet a = 1;\n=======\nlet a = 2;\n>>>>>>> REPLACE\n", "javascript").is_err());
        assert!(validate_generated_file("let a = 1;\nconsole.log(a << 2);\n", "javascript").is_ok(), "a shift is no marker");
    }

    #[test]
    fn a_continuation_that_starts_over_is_joined_at_the_cut() {
        let before = "let transactions = [];\nconst form = document.getElementById('form');\nfunction renderList() {\n  list.innerHTML = '';\n  transactions.forEach(draw);\n}\nfunction drawBal";
        // Went on properly: left alone.
        assert_eq!(restarted_continuation_stitched(before, "ance() {\n  total.textContent = sum();\n}\n"), None);
        // Started over and caught up: the original, then only what is new after the cut.
        let restart = "let transactions = [];\nconst form = document.getElementById('form');\nfunction renderList() {\n  list.innerHTML = '';\n  transactions.forEach(draw);\n}\nfunction drawBalance() {\n  total.textContent = sum();\n}\n";
        let joined = restarted_continuation_stitched(before, restart).expect("a restart");
        assert_eq!(joined.matches("let transactions = [];").count(), 1, "{joined}");
        assert!(joined.contains("function drawBalance() {\n  total.textContent = sum();"), "{joined}");
        // Started over and never caught up: a whole new file, which stands alone.
        let fresh = "let transactions = [];\nconst form = document.getElementById('form');\ninit();\n";
        assert_eq!(restarted_continuation_stitched(before, fresh).as_deref(), Some(fresh));
    }

    #[test]
    fn a_missing_module_keeps_its_class_and_gets_the_export_it_lacks() {
        let names = vec!["Planner".to_string()];
        let class = "export class Planner {\n  add() {}\n}\n";
        assert_eq!(with_names_exported(class, &names).as_deref(), Some(class), "export class counts");
        let bare = "class Planner {\n  add() {}\n}\n";
        assert_eq!(with_names_exported(bare, &names).as_deref(), Some(class), "the export is added in code");
        assert_eq!(with_names_exported("function Planner() {}\nexport { Planner };\n", &names).as_deref(), Some("function Planner() {}\nexport { Planner };\n"));
        assert_eq!(with_names_exported("class PlannerView {}\n", &names), None, "a longer name is another name");
        assert_eq!(with_names_exported("  const Planner = 1;\n", &names), None, "not at the top level");
        let two = vec!["load".to_string(), "save".to_string()];
        assert_eq!(with_names_exported("export function load() {}\nasync function save() {}", &two).as_deref(), Some("export function load() {}\nexport async function save() {}"));
    }

    /// The robot's change request (2026-10-29), on a calendar whose one plain
    /// script is long.
    #[test]
    fn a_feature_added_to_a_long_script_gets_its_own_file() {
        let folder = std::env::temp_dir().join(format!("gc-feature-file-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let page = "<html><body>\n    <div id=\"calendarGrid\"></div>\n    <script src=\"app.js\"></script>\n</body></html>\n";
        let mut script = String::from("const state = { tasks: {} };\nfunction renderCalendar() {\n  draw();\n}\nclass Store {}\n");
        while script.len() < FEATURE_FILE_MIN_CHARS {
            script.push_str("// filler line for a long script\n");
        }
        std::fs::write(folder.join("index.html"), page).unwrap();
        std::fs::write(folder.join("app.js"), &script).unwrap();
        let request = "Add a habit tracker under the calendar: a box and a button to add a habit, and a checkbox next to each habit to tick it off for today.";
        let mut plan = vec![
            crate::pro_plan::PlannedFile { file_name: "index.html".into(), language: "html".into(), brief: "Add the habit section".into() },
            crate::pro_plan::PlannedFile { file_name: "app.js".into(), language: "javascript".into(), brief: "Add the habit tracker logic".into() },
        ];
        let made = plan_new_feature_in_its_own_file(&mut plan, request, folder.to_str().unwrap());
        assert_eq!(made, Some(("habit-tracker.js".to_string(), "app.js".to_string())));
        let names: Vec<&str> = plan.iter().map(|p| p.file_name.as_str()).collect();
        assert_eq!(names, ["index.html", "habit-tracker.js"]);
        assert!(plan[1].brief.contains("state, renderCalendar, Store"), "{}", plan[1].brief);
        let loaded = feature_script_loaded(page, "habit-tracker.js", "app.js").unwrap();
        assert!(loaded.contains("<script src=\"app.js\"></script>\n    <script src=\"habit-tracker.js\" defer></script>"), "{loaded}");
        assert!(feature_script_loaded(&loaded, "habit-tracker.js", "app.js").is_none());

        // A fix is not a feature; a short script is edited as before.
        let mut fix = plan.clone();
        assert!(plan_new_feature_in_its_own_file(&mut fix, "fix the add button, it is broken", folder.to_str().unwrap()).is_none());
        std::fs::write(folder.join("app.js"), "const a = 1;\n").unwrap();
        let mut short = vec![crate::pro_plan::PlannedFile { file_name: "app.js".into(), language: "javascript".into(), brief: "x".into() }];
        assert!(plan_new_feature_in_its_own_file(&mut short, request, folder.to_str().unwrap()).is_none());
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(feature_file_name("añade un contador de días al calendario"), "contador.js");
        // Bug reports that say "add" are not features (review, 2026-10-29).
        for report in [
            "the add button doesn't work",
            "el botón de añadir no funciona",
            "the add task button does nothing",
            "When I add a task the calendar resets",
        ] {
            assert!(!adds_a_feature(report), "{report}");
        }
        for feature in ["add a dark mode switch", request, "can you add a timer", "quiero añadir un contador", "añádele un reloj"] {
            assert!(adds_a_feature(feature), "{feature}");
        }
        assert_eq!(feature_file_name("añádele un reloj"), "reloj.js");
        // A CDN's chart.js is not the new chart.js; a single-quoted ./app.js is found.
        let cdn = "<script src=\"https://cdn.jsdelivr.net/npm/chart.js\"></script>\n<script src=\"app.js\"></script>";
        assert!(feature_script_loaded(cdn, "chart.js", "app.js").is_some_and(|p| p.contains("<script src=\"chart.js\" defer></script>")));
        assert!(feature_script_loaded("<script src='./app.js'></script>", "x.js", "app.js").is_some());
    }

    #[test]
    fn a_picked_ai_plans_and_writes_the_whole_build() {
        let (plan, code) = build_model_paths(
            Some("C:/models/gemma.gguf".to_string()),
            "C:/models/reasoning.gguf".to_string(),
            "C:/models/coder.gguf".to_string(),
        );
        assert_eq!(plan, "C:/models/gemma.gguf");
        assert_eq!(code, "C:/models/gemma.gguf");

        let (plan, code) = build_model_paths(
            None,
            "C:/models/reasoning.gguf".to_string(),
            "C:/models/coder.gguf".to_string(),
        );
        assert_eq!(plan, "C:/models/reasoning.gguf", "automatic keeps its two-model split");
        assert_eq!(code, "C:/models/coder.gguf");
    }

    #[test]
    fn a_pick_that_is_not_on_disk_falls_back_to_automatic() {
        assert_eq!(chosen_build_model_path(None), None);
        assert_eq!(chosen_build_model_path(Some("  ")), None);
        assert_eq!(chosen_build_model_path(Some("no-such-model")), None);
    }

    #[test]
    fn a_plan_ends_at_its_marker_even_when_the_model_keeps_talking() {
        let raw = "index.html | Homepage with hero and hours
styles.css | Warm bakery styles
PROJECT_PLAN_COMPLETE
Here is some extra explanation
index.html | again";
        let plan = finish_project_plan(raw).expect("the marker finishes the plan");
        assert!(crate::pro_plan::plan_has_end_marker(&plan));
        assert_eq!(crate::pro_plan::parse_plan(&plan).len(), 2);
        assert!(!plan.contains("extra explanation"));
    }

    #[test]
    fn a_plan_is_decided_after_one_pass() {
        let rambling = "index.html | Homepage
menu.html | The menu
Now let me describe each page in detail. The homepage greets";
        let plan = finish_project_plan(rambling).expect("listed files are kept");
        assert_eq!(crate::pro_plan::parse_plan(&plan).len(), 2);

        let code = "<!DOCTYPE html>
<html><body><h1>Fresh bread</h1>";
        assert!(finish_project_plan(code).is_err());
        assert!(finish_project_plan("PROJECT_PLAN_COMPLETE").is_err(), "a marker alone is not a plan");
    }

    #[test]
    fn a_plan_never_gets_the_whole_context_window() {
        assert_eq!(generation_token_budget("project-plan", 4_096), PLAN_MAX_TOKENS);
        assert_eq!(generation_token_budget("project-plan", 1_024), 1_024, "never above the window");
        assert_eq!(generation_token_budget("html", 4_096), 4_096, "files keep the full window");
    }

    #[test]
    fn a_round_that_adds_nothing_is_not_progress() {
        // The 2026-09-13 run: seven rounds, each ending on 15,134 characters.
        assert!(!continuation_made_progress(15_134, 15_134));
        assert!(!continuation_made_progress(15_134, 15_140));
        assert!(continuation_made_progress(15_134, 15_900));
    }

    #[test]
    fn a_cut_off_plan_keeps_the_files_it_already_listed() {
        let cut = "index.html | Homepage with menu and hours\nstyles.css | Shared bakery styles\nmenu.js | Renders the me";
        let plan = salvage_project_plan(cut).expect("listed files are kept");
        assert!(crate::pro_plan::plan_has_end_marker(&plan));
        let files = crate::pro_plan::parse_plan(&plan);
        assert!(files.iter().any(|file| file.file_name == "index.html"));
        assert!(files.iter().any(|file| file.file_name == "styles.css"));
    }

    #[test]
    fn code_written_instead_of_a_plan_is_not_salvaged() {
        let code = "<!DOCTYPE html>\n<html>\n<head><title>Bakery</title></head>\n<body><h1>Fresh bread</h1>";
        assert_eq!(salvage_project_plan(code), None);
    }

    #[test]
    fn extract_primary_content_strips_a_closed_fence() {
        let text = "```html\n<p>hi</p>\n```\n";
        assert_eq!(extract_primary_content(text), "<p>hi</p>");
    }

    #[test]
    fn extract_primary_content_drops_a_trailing_echo_after_the_close() {
        let text = "```html\n<p>hi</p>\n```\nHere's the file again: <p>hi</p>";
        assert_eq!(extract_primary_content(text), "<p>hi</p>");
    }

    #[test]
    fn extract_primary_content_still_strips_an_unclosed_opening_fence() {
        // Reproduces a real generation that got cut off (Stop clicked, or
        // the context window filled up) before the model wrote the closing
        // fence — the saved file must not end up with a literal ```html at
        // the top of it.
        let text = "```html\n<!doctype html>\n<html>\n<head><title>Sweet Rise</title>";
        assert_eq!(
            extract_primary_content(text),
            "<!doctype html>\n<html>\n<head><title>Sweet Rise</title>"
        );
    }

    #[test]
    fn extract_primary_content_passes_through_unfenced_text() {
        let text = "  <!doctype html><html></html>  ";
        assert_eq!(
            extract_primary_content(text),
            "<!doctype html><html></html>"
        );
    }

    #[test]
    fn a_first_line_that_is_only_the_file_name_is_dropped() {
        // E2B's game.js, 2026-10-21: the bare name stopped the whole script.
        let game = "game.js\nconst GAME_DURATION = 20;\nstartGame();";
        assert_eq!(without_file_name_line(game, "game.js"), "const GAME_DURATION = 20;\nstartGame();");
        assert_eq!(without_file_name_line("**js/game.js**\nlet a = 1;", "js/game.js"), "let a = 1;");
        assert_eq!(without_file_name_line("style.css\r\nbody { margin: 0; }", "css/style.css"), "body { margin: 0; }");
        // A comment, real code and a lone name with nothing after it stay.
        for kept in ["// game.js\nlet a = 1;", "let a = 1;\ngame.js", "game.js", "game.js is the main loop\nlet a = 1;"] {
            assert_eq!(without_file_name_line(kept, "game.js"), kept);
        }
        assert_eq!(file_name_in("Finish the complete target file game.js (javascript) for: a game"), "game.js");
    }

    #[test]
    fn markdown_keeps_its_own_fenced_examples() {
        let markdown = "# Usage\n\n```ts\nconsole.log('hello');\n```\n";
        assert_eq!(
            cleaned_generated_content(markdown, "markdown"),
            markdown.trim()
        );
    }

    #[test]
    fn a_change_that_drops_a_method_still_in_use_gets_it_back() {
        // E2B, "add a habit tracker", 2026-10-26: taskManager.js rewritten
        // with habit methods only; app.js still calls addTask.
        let old = "export class TaskManager {\n    constructor() {\n        this.tasks = [];\n    }\n\n    addTask(date, text) {\n        this.tasks.push({ date, text });\n    }\n\n    getAllTasks() {\n        return this.tasks;\n    }\n\n    unusedHelper() {\n        return 1;\n    }\n}\n";
        let new = "export class TaskManager {\n    constructor() {\n        this.tasks = [];\n    }\n\n    addHabit(date, name) {\n        this.tasks.push({ date, name });\n    }\n}\n";
        let folder = std::env::temp_dir().join(format!("gc-dropped-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("app.js"), "this.taskManager.addTask(d, t);\nconst all = this.taskManager.getAllTasks();\n").unwrap();
        let originals = vec![("taskManager.js".to_string(), Some(old.to_string()))];
        let mut files = vec![("taskManager.js".to_string(), new.to_string())];
        restore_dropped_definitions(&folder.to_string_lossy(), &originals, &mut files);
        let fixed = &files[0].1;
        assert!(fixed.contains("addTask(date, text) {"), "{fixed}");
        assert!(fixed.contains("getAllTasks() {"), "{fixed}");
        assert!(fixed.contains("addHabit(date, name) {"), "the new method stays");
        assert!(!fixed.contains("unusedHelper"), "only what is still called");
        assert!(fixed.trim_end().ends_with('}'), "still one closed class: {fixed}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_class_nothing_defines_is_set_aside() {
        // E4B, "add a habit tracker", 2026-10-26.
        let app = "function renderCalendar() {}\ndocument.addEventListener('DOMContentLoaded', () => {\n    renderCalendar();\n    const calendar = new Calendar(calendarApp);\n    calendar.init();\n    renderHabitTracker();\n});\n";
        let files = vec![("app.js".to_string(), app.to_string())];
        let fixed = undefined_constructions_removed(&["Uncaught ReferenceError: Calendar is not defined (app.js:4)".to_string()], &files);
        assert_eq!(fixed.len(), 1);
        let text = &fixed[0].1;
        assert!(text.contains("    // const calendar = new Calendar(calendarApp); (GreenCube: Calendar is not defined anywhere)"), "{text}");
        assert!(text.contains("    // calendar.init();"), "{text}");
        assert!(text.contains("\n    renderHabitTracker();"), "the rest still runs: {text}");
        // Defined in another file: a load-order problem, left alone.
        let files = vec![("app.js".to_string(), app.to_string()), ("calendar.js".to_string(), "class Calendar {}".to_string())];
        assert!(undefined_constructions_removed(&["Calendar is not defined (app.js:4)".to_string()], &files).is_empty());
        // A plain function call is not this case.
        let files = vec![("app.js".to_string(), "Render();\n".to_string())];
        assert!(undefined_constructions_removed(&["Render is not defined (app.js:1)".to_string()], &files).is_empty());
    }

    #[test]
    fn a_missing_export_is_sent_to_the_module_and_a_copy_is_named() {
        let calendar = "export class Calendar {
  constructor() {
    this.day = 1;
    this.month = 2;
    this.year = 3;
  }
  next() {
    this.month += 1;
  }
  prev() {
    this.month -= 1;
  }
}
";
        let files = vec![
            ("src/calendar.js".to_string(), format!("import {{ TaskManager }} from './taskManager.js';
{calendar}")),
            ("src/taskManager.js".to_string(), calendar.to_string()),
        ];
        let error = "Uncaught SyntaxError: The requested module './taskManager.js' does not provide an export named 'TaskManager' (calendar.js:1)".to_string();
        assert_eq!(super::missing_export(&error), Some(("taskManager.js".to_string(), "TaskManager".to_string())));
        let problems = super::runtime_problems(&[error], &files);
        assert_eq!(problems[0].file_name, "src/taskManager.js", "the module, not the importer");
        assert!(problems[0].message.contains("repeats calendar.js") && problems[0].message.contains("export class TaskManager"), "{}", problems[0].message);
        assert_eq!(super::names_imported_from(&files, "src/taskManager.js"), vec!["TaskManager".to_string()]);
    }

    #[test]
    fn an_add_written_in_two_scripts_is_named_for_the_repair() {
        let files = vec![
            ("src/taskManager.js".to_string(), "export class TaskManager {\n    addTask(date, text) {\n        this.tasks.push({ date, text });\n    }\n}\n".to_string()),
            ("src/calendar.js".to_string(), "export class Calendar {\n    addTask(dateString, taskText) {\n        this.tasks.push({ dateString, taskText });\n        this.render();\n    }\n}\n".to_string()),
            ("src/app.js".to_string(), "button.onclick = () => { this.taskManager.addTask(d, t); };\n".to_string()),
        ];
        let hint = adding_written_twice(&files).unwrap();
        assert!(hint.starts_with("addTask is written twice, in src/taskManager.js and in src/calendar.js"), "{hint}");
        assert!(adding_written_twice(&files[2..]).is_none());
    }

    #[test]
    fn a_button_the_request_names_is_looked_for_on_the_page() {
        let asked = "Add a habit tracker under the calendar: a box and a button to add a habit, and a checkbox next to each habit to tick it off for today.";
        let without = vec![("src/calendar.js".to_string(), "el.innerHTML = `<input type=\"checkbox\" class=\"habit-checkbox\"><button id=\"addTaskBtn\">Add Task</button>`;".to_string())];
        let missing = asked_buttons_missing(asked, &without);
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(missing[0].starts_with("The request asks for a button to add habit"), "{}", missing[0]);
        let with = vec![("index.html".to_string(), "<input id=\"habitInput\"><button id=\"addHabitBtn\">Add</button>".to_string())];
        assert!(asked_buttons_missing(asked, &with).is_empty());
        let made = vec![("app.js".to_string(), "const b = document.createElement('button'); b.textContent = 'Añadir hábito';".to_string())];
        assert!(asked_buttons_missing("pon un botón para añadir un hábito", &made).is_empty());
        assert!(asked_buttons_missing("make the calendar blue", &without).is_empty());
        let start = vec![("index.html".to_string(), "<button id=\"go\">Start</button>".to_string())];
        assert!(asked_buttons_missing("a timer with a button to start the countdown", &start).is_empty());
    }

    #[test]
    fn a_date_read_back_as_text_is_made_a_date_again() {
        let files = vec![
            ("utils.js".to_string(), "export function day(date) {\n    return date.toLocaleDateString('en-US', { weekday: 'long' });\n}\nconst x = update.getDay();\n".to_string()),
            ("app.js".to_string(), "render();\n".to_string()),
        ];
        let fixed = dates_read_back_as_dates(&["date.toLocaleDateString is not a function".to_string()], &files);
        assert_eq!(fixed.len(), 1);
        assert_eq!(fixed[0].1, "export function day(date) {\n    return new Date(date).toLocaleDateString('en-US', { weekday: 'long' });\n}\nconst x = update.getDay();\n");
        assert!(dates_read_back_as_dates(&["addTask is not a function".to_string()], &files).is_empty());
    }

    #[test]
    fn files_nothing_builds_leave_the_plan_of_a_plain_page() {
        use crate::pro_plan::PlannedFile;
        let file = |name: &str, brief: &str| PlannedFile { file_name: name.into(), language: crate::code_project::language_for(name), brief: brief.into() };
        let folder = std::env::temp_dir().join(format!("gc-plain-page-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("index.html"), "<body><div id=\"app\"></div><script src=\"script.js\" defer></script></body>").unwrap();
        let on_disk = vec!["index.html".to_string(), "script.js".to_string(), "style.css".to_string()];
        // A change: the React files go, their part goes to script.js.
        let mut plan = vec![file("src/App.tsx", "habit list state"), file("src/components/AddHabit.tsx", "form to add a habit")];
        plan_kept_to_what_the_page_runs(&mut plan, &on_disk, folder.to_str().unwrap());
        assert_eq!(plan.len(), 1, "{plan:?}");
        assert_eq!(plan[0].file_name, "script.js");
        assert!(plan[0].brief.contains("habit list state") && plan[0].brief.contains("form to add a habit"), "{}", plan[0].brief);
        // A first build: the plain files stay as planned.
        let empty = std::env::temp_dir().join(format!("gc-plain-page-new-{}", std::process::id()));
        let mut plan = vec![file("index.html", "page"), file("script.js", "calendar"), file("src/main.tsx", "mount")];
        plan_kept_to_what_the_page_runs(&mut plan, &[], empty.to_str().unwrap());
        assert_eq!(plan.iter().map(|p| p.file_name.as_str()).collect::<Vec<_>>(), ["index.html", "script.js"]);
        assert_eq!(plan[1].brief, "calendar");
        // A planned React app with no plain script: left alone.
        let mut plan = vec![file("package.json", "vite"), file("index.html", "page"), file("src/main.tsx", "mount")];
        plan_kept_to_what_the_page_runs(&mut plan, &[], empty.to_str().unwrap());
        assert_eq!(plan.len(), 3);
        // A package.json in the same plan as a plain script builds nothing.
        let mut plan = vec![file("index.html", "page"), file("game.js", "game"), file("package.json", "react"), file("src/components/Button.tsx", "button")];
        plan_kept_to_what_the_page_runs(&mut plan, &[], empty.to_str().unwrap());
        assert_eq!(plan.iter().map(|p| p.file_name.as_str()).collect::<Vec<_>>(), ["index.html", "game.js"]);
        // Only React files and no plain script anywhere: nothing to send them to.
        let mut plan = vec![file("index.html", "page"), file("src/App.jsx", "app")];
        plan_kept_to_what_the_page_runs(&mut plan, &[], empty.to_str().unwrap());
        assert_eq!(plan.len(), 2);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_change_planned_into_a_script_the_page_never_runs_goes_to_one_it_runs() {
        use crate::pro_plan::PlannedFile;
        let file = |name: &str, brief: &str| PlannedFile { file_name: name.into(), language: crate::code_project::language_for(name), brief: brief.into() };
        let folder = std::env::temp_dir().join(format!("gc-dead-script-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("index.html"), "<body><script type=\"module\" src=\"src/app.js\"></script></body>").unwrap();
        std::fs::write(folder.join("src/app.js"), "import { Calendar } from './calendar.js';\nnew Calendar();\n").unwrap();
        std::fs::write(folder.join("src/calendar.js"), "export class Calendar {}\n").unwrap();
        std::fs::write(folder.join("src/main.js"), "import { Calendar } from './calendar.js';\nnew Calendar();\n").unwrap();
        let on_disk = vec!["index.html".to_string(), "src/app.js".to_string(), "src/calendar.js".to_string(), "src/main.js".to_string()];
        let dir = folder.to_str().unwrap();
        // main.js is never loaded: its part goes to the calendar the page imports.
        let mut plan = vec![file("src/main.js", "habit tracker"), file("src/calendar.js", "habit list")];
        plan_kept_off_scripts_the_page_never_runs(&mut plan, &on_disk, dir);
        assert_eq!(plan.len(), 1, "{plan:?}");
        assert_eq!(plan[0].file_name, "src/calendar.js");
        assert!(plan[0].brief.contains("habit list") && plan[0].brief.contains("habit tracker"), "{}", plan[0].brief);
        // Alone in the plan: it goes to the script the page loads.
        let mut plan = vec![file("src/main.js", "habit tracker")];
        plan_kept_off_scripts_the_page_never_runs(&mut plan, &on_disk, dir);
        assert_eq!(plan[0].file_name, "src/app.js");
        // Scripts that run, and new files, stay as planned.
        let mut plan = vec![file("src/app.js", "a"), file("src/habits.js", "b")];
        plan_kept_off_scripts_the_page_never_runs(&mut plan, &on_disk, dir);
        assert_eq!(plan.len(), 2);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_function_reading_what_its_callers_pass_gets_parameters() {
        // Mellum, calendar, 2026-10-26.
        let script = "function init() {\n  renderCalendar();\n}\n\nfunction renderCalendar() {\n  const now = new Date();\n  const year = prevYear || now.getFullYear();\n  prev.addEventListener('click', () => {\n    const prevYear = 2025;\n    renderCalendar(prevYear, prevMonthYear);\n  });\n}\n";
        let files = vec![("script.js".to_string(), script.to_string())];
        let fixed = missing_parameters_given(&["Uncaught ReferenceError: prevYear is not defined (script.js:7)".to_string()], &files);
        assert_eq!(fixed.len(), 1);
        assert!(fixed[0].1.contains("function renderCalendar(prevYear, prevMonthYear) {"), "{}", fixed[0].1);
        assert!(fixed[0].1.contains("function init() {\n  renderCalendar();"), "the bare call stays: {}", fixed[0].1);
        // The failing line is not in a "()" function: nothing.
        assert!(missing_parameters_given(&["prevYear is not defined (script.js:2)".to_string()], &files).is_empty());
        // No call passes that name: nothing.
        assert!(missing_parameters_given(&["year2 is not defined (script.js:7)".to_string()], &files).is_empty());
    }

    #[test]
    fn a_page_missing_only_its_closing_tags_is_closed() {
        let page = "<!DOCTYPE html>\n<html>\n<body>\n<canvas id=\"game\"></canvas>\n<script src=\"game.js\"></script>\n";
        assert!(has_unfinished_html_document(page));
        let closed = html_closed(page);
        assert!(closed.ends_with("<script src=\"game.js\"></script>\n</body>\n</html>\n"), "{closed}");
        assert!(!has_unfinished_html_document(&closed));
        // An inline script left open is closed before the body.
        let closed = html_closed("<html><body><script>\nstart();\n");
        assert!(closed.ends_with("start();\n</script>\n</body>\n</html>\n"), "{closed}");
    }

    #[test]
    fn a_box_drawn_again_replaces_the_last_one() {
        // E4B, "add a habit tracker", 2026-10-26: four trackers, one wired.
        let app = "function renderCalendar() {\n    renderHabitTracker();\n}\n\nfunction renderHabitTracker() {\n    const habitTrackerContainer = document.createElement('div');\n    habitTrackerContainer.className = 'habit-tracker';\n    const addHabitBtn = document.createElement('button');\n    addHabitBtn.id = 'addHabitBtn';\n    habitTrackerContainer.appendChild(addHabitBtn);\n    document.body.appendChild(habitTrackerContainer);\n    document.getElementById('addHabitBtn')?.addEventListener('click', add);\n}\n";
        let files = vec![("index.html".to_string(), "<div id=\"calendarGrid\"></div>".to_string()), ("app.js".to_string(), app.to_string())];
        let error = "4 elements share the id \"addHabitBtn\": the code that builds them runs more than once, and only the first one is wired up".to_string();
        let fixed = rerendered_boxes_replaced(&[error.clone()], &files);
        assert_eq!(fixed.len(), 1);
        let text = &fixed[0].1;
        assert!(
            text.contains("function renderHabitTracker() {\n    document.querySelectorAll('.habit-tracker').forEach((old) => old.remove());"),
            "{text}"
        );
        assert_eq!(text.matches("old.remove()").count(), 1, "only the function that builds it");
        // Already fixed: nothing more.
        let files = vec![("app.js".to_string(), text.clone())];
        assert!(rerendered_boxes_replaced(&[error.clone()], &files).is_empty());
        // The page's own markup uses the class: left alone.
        let files = vec![("index.html".to_string(), "<div class=\"habit-tracker\"></div>".to_string()), ("app.js".to_string(), app.to_string())];
        assert!(rerendered_boxes_replaced(&[error.clone()], &files).is_empty());
        // Unless the page's box is one more copy, holding the doubled id.
        let page = "<div class=\"habit-tracker\"><button id=\"addHabitBtn\">Add Habit</button></div>";
        let files = vec![("index.html".to_string(), page.to_string()), ("app.js".to_string(), app.to_string())];
        assert_eq!(rerendered_boxes_replaced(&[error], &files).len(), 1);
    }

    #[test]
    fn a_constant_assigned_again_becomes_let() {
        let files = vec![(
            "src/app.js".to_string(),
            "const habits = [];\nconst total = 0;\nfunction add() {\n  habits.push(1);\n  total += 1;\n}\n".to_string(),
        )];
        let fixed = constants_reassigned_fixed(&["Uncaught TypeError: Assignment to constant variable. (app.js:5)".to_string()], &files);
        assert_eq!(fixed.len(), 1);
        assert!(fixed[0].1.contains("let total = 0;"), "{}", fixed[0].1);
        assert!(fixed[0].1.contains("const habits = [];"), "only the one reassigned");
        // A property is not a const: nothing to do.
        let files = vec![("app.js".to_string(), "const app = {};\napp.count = 1;\n".to_string())];
        assert!(constants_reassigned_fixed(&["Assignment to constant variable. (app.js:2)".to_string()], &files).is_empty());
        // Another error: nothing to do.
        assert!(constants_reassigned_fixed(&["x is not defined (app.js:2)".to_string()], &files).is_empty());
    }

    #[test]
    fn code_that_repeats_itself_is_stopped() {
        let stuck = format!("<<<<<<< SEARCH\nlet a = 1;\n=======\nlet a = 2;\n{}", ">>>>>>> REPLACE\n".repeat(150));
        assert!(code_is_looping(&stuck));
        // A long level map of identical rows inside a real file is not a loop.
        let game = format!(
            "const map = [\n{}];\nfunction draw() {{\n  ctx.fillRect(0, 0, 10, 10);\n}}\n",
            "  [0, 0, 0, 0, 0, 0, 0, 0],\n".repeat(130)
        );
        assert!(!code_is_looping(&game));
        assert!(!code_is_looping("short"));
    }

    /// A change that rewrote only scripts still opens the project's page.
    #[test]
    fn a_change_to_scripts_still_opens_the_page() {
        let folder = std::env::temp_dir().join(format!("gc-entry-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let folder_str = folder.to_string_lossy().to_string();
        let scripts = vec![("src/app.js".to_string(), String::new())];
        assert!(entry_page(&folder_str, &scripts).is_none(), "no page on disk yet");
        std::fs::write(folder.join("index.html"), "<!DOCTYPE html>").unwrap();
        assert_eq!(entry_page(&folder_str, &scripts), Some(folder.join("index.html")));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A page error is pinned on the file the browser named, or else the script.
    #[test]
    fn a_page_error_is_pinned_on_the_right_file() {
        let files = vec![
            ("index.html".to_string(), String::new()),
            ("style.css".to_string(), String::new()),
            ("game.js".to_string(), String::new()),
            ("ui.js".to_string(), String::new()),
        ];
        let problems = runtime_problems(
            &["Uncaught TypeError: paddle is undefined (ui.js)".to_string(), "Script error.".to_string()],
            &files,
        );
        assert_eq!(problems[0].file_name, "ui.js");
        assert!(problems[0].message.contains("paddle is undefined"));
        assert_eq!(problems[1].file_name, "game.js", "unnamed: the first script");

        // With a line number, the repair is shown the line itself.
        let files = vec![("src/app.js".to_string(), "const count = 0;\nfunction add() {\n  count = count + 1;\n}".to_string())];
        let problems = runtime_problems(&["Uncaught TypeError: Assignment to constant variable. (app.js:3)".to_string()], &files);
        assert_eq!(problems[0].file_name, "src/app.js");
        assert!(problems[0].message.contains("Line 3 is: count = count + 1;"), "{}", problems[0].message);
    }

    /// What the engine says around the code reaches the person; filler and the
    /// code itself do not.
    #[test]
    fn the_engines_words_around_the_code_are_kept() {
        let raw = "Here is the complete file:
```js
const x = 1;
```
Open index.html in Chrome and press Space to start. Want sound effects too?";
        let words = engine_words_outside_code(raw).expect("words");
        assert!(words.contains("press Space to start"), "{words}");
        assert!(words.contains("sound effects"), "{words}");
        assert!(!words.contains("Here is"), "{words}");
        assert!(!words.contains("const x"), "{words}");

        // Code with no fence is all code: nothing was said.
        assert!(engine_words_outside_code("const x = 1;
console.log(x);").is_none());
        // Only filler around the code: nothing worth showing.
        assert!(engine_words_outside_code("Sure! Here's the file:
```css
body{}
```").is_none());
        // Words between change blocks count too.
        let edit = "<<<<<<< SEARCH
let a = 1;
=======
let a = 2;
>>>>>>> REPLACE
I also slowed the ball down so the game is easier.";
        assert!(engine_words_outside_code(edit).expect("edit words").contains("slowed the ball"));

        assert_eq!(file_name_in("Finish the complete target file game.js (javascript) for: pong"), "game.js");
        assert_eq!(file_name_in("Finish the change to src/app.ts"), "src/app.ts");
    }

    #[test]
    fn a_fence_inside_normal_content_is_not_treated_as_an_answer_wrapper() {
        let content = "const docs = `example`;\n// ```ts is discussed below";
        assert_eq!(extract_primary_content(content), content);
    }

    #[test]
    fn generated_html_must_be_complete_before_it_is_saved() {
        assert!(validate_generated_file(
            "<!doctype html><html><head><style>body { color: red; }",
            "html"
        )
        .is_err());
        assert!(
            validate_generated_file("<!doctype html><html><body>Hello</body></html>", "html")
                .is_ok()
        );
        assert!(validate_generated_file("<section>Hello</section>", "html").is_ok());
        assert!(validate_generated_file("const answer = 42;", "javascript").is_ok());
    }

    #[test]
    fn generated_source_with_obviously_open_structures_is_rejected() {
        assert!(validate_generated_file(
            "export function start() {\n  console.log('running');",
            "typescript"
        )
        .is_err());
        assert!(validate_generated_file(
            "export function start() {\n  console.log('running');\n}",
            "typescript"
        )
        .is_ok());
        assert!(validate_generated_file("def start():", "python").is_err());
        assert!(validate_generated_file("def start():\n    return True", "python").is_ok());
        assert!(validate_generated_file(
            r##"fn main() { let value = r#"{raw}"#; println!("{value}"); }"##,
            "rust"
        )
        .is_ok());
    }

    #[test]
    fn full_project_file_prompt_stays_bounded_for_large_plans() {
        let plan = (0..crate::pro_plan::MAX_PLANNED_FILES)
            .map(|index| crate::pro_plan::PlannedFile {
                file_name: format!(
                    "src/features/feature-{index}/{}-module.ts",
                    "descriptive".repeat(7)
                ),
                language: "typescript".to_string(),
                brief: "Implement a complete production module with consistent exported contracts."
                    .repeat(5),
            })
            .collect::<Vec<_>>();
        let prompt = build_project_file_prompt(
            &"Detailed request ".repeat(1_000),
            &plan,
            &plan[0],
            Some(&"x".repeat(MAX_PROJECT_UPDATE_INPUT_CHARS)),
            &[("src/complete.ts".to_string(), "y".repeat(5_000))],
            &[("package.json".to_string(), "z".repeat(5_000))],
        );
        assert!(
            prompt.chars().count() < 13_000,
            "bounded prompt was {} chars",
            prompt.chars().count()
        );
    }

    #[test]
    fn autonomous_repair_prompt_is_bounded_and_does_not_invite_test_weakening() {
        let diagnostic = format!(
            "{}ROOT_CAUSE_AT_DIAGNOSTIC_TAIL",
            "compiler diagnostic ".repeat(1_000)
        );
        let prompt = build_autonomous_repair_prompt(
            &format!(
                "KEEP_THE_REQUESTED_FEATURE\n{}",
                "Build the requested feature correctly. ".repeat(500)
            ),
            "test",
            &diagnostic,
            1,
        );
        assert!(prompt.chars().count() < 2_500);
        assert!(prompt.contains("REPAIR ATTEMPT: 1 of 2"));
        assert!(prompt.contains("Do not delete, skip, weaken, or rewrite tests"));
        assert!(prompt.contains("Do not disable type checking"));
        assert!(prompt.contains("Fix the implementation rather than hiding the failure"));
        assert!(head_chars(&prompt, 1_200).contains("ROOT_CAUSE_AT_DIAGNOSTIC_TAIL"));
        assert!(head_chars(&prompt, 2_000).contains("KEEP_THE_REQUESTED_FEATURE"));
    }

    #[test]
    fn autonomous_repair_plan_rejects_protected_test_paths_only() {
        for protected in [
            "tests/unit.rs",
            "src/test/helpers.ts",
            "src/__tests__/App.tsx",
            "spec/models/user_spec.rb",
            "src/__snapshots__/App.snap",
            "src/App.test.tsx",
            "src/App.SPEC.TS",
            "test_app.py",
            "app_test.py",
            "src/parser_test.go",
            "src/user_spec.rb",
            "src/UserTest.java",
            "src/TestWidget.cs",
            "test.js",
            r"src\tests\windows.rs",
        ] {
            assert!(
                is_protected_repair_path(protected),
                "{protected} should be protected"
            );
            let plan = vec![crate::pro_plan::PlannedFile {
                file_name: protected.to_string(),
                language: "typescript".to_string(),
                brief: "Do not touch this during repair".to_string(),
            }];
            assert!(validate_repair_plan(&plan).is_err());
        }

        for implementation in [
            "src/contest/results.ts",
            "src/test_utils.ts",
            "src/specification.ts",
            "src/testing.ts",
            "src/latest.ts",
            "src/Specimen.ts",
            "src/Testament.ts",
            "src/tsconfig-reader.ts",
            "src/App.tsx",
        ] {
            assert!(
                !is_protected_repair_path(implementation),
                "{implementation} should remain repairable"
            );
        }
    }

    #[test]
    fn autonomous_repair_rejects_validation_and_ci_configuration() {
        for protected in [
            "tsconfig.json",
            "config/tsconfig.build.json",
            "jsconfig.json",
            ".eslintrc.cjs",
            "eslint.config.js",
            ".stylelintrc.json",
            "stylelint.config.mjs",
            "vitest.config.ts",
            "jest.config.js",
            "playwright.config.ts",
            "cypress.config.ts",
            "pytest.ini",
            "conftest.py",
            "mypy.ini",
            "pyrightconfig.json",
            "ruff.toml",
            ".golangci.yml",
            "clippy.toml",
            ".github/workflows/ci.yml",
            ".circleci/config.yml",
            ".buildkite/pipeline.yml",
            ".gitlab-ci.yml",
            "azure-pipelines.yml",
            "Jenkinsfile",
        ] {
            assert!(
                is_protected_repair_path(protected),
                "{protected} should be protected"
            );
        }

        for implementation_or_multi_purpose_config in [
            "src/contest/results.ts",
            "src/specification.ts",
            "src/configuration.ts",
            "vite.config.ts",
            "package.json",
            "Cargo.toml",
            "pyproject.toml",
        ] {
            assert!(
                !is_protected_repair_path(implementation_or_multi_purpose_config),
                "{implementation_or_multi_purpose_config} should remain repairable"
            );
        }
    }

    #[test]
    fn autonomous_repair_preserves_the_entire_package_scripts_object() {
        let existing = r#"{
            "scripts": {"test": "vitest run", "build": "vite build"},
            "dependencies": {"react": "18"}
        }"#;
        let dependency_update = r#"{
            "dependencies": {"react": "19", "zod": "4"},
            "scripts": {"build": "vite build", "test": "vitest run"}
        }"#;
        assert!(validate_planned_candidate(
            dependency_update,
            "json",
            true,
            "package.json",
            Some(existing),
        )
        .is_ok());

        for changed_scripts in [
            r#"{"scripts":{"test":"echo pass","build":"vite build"}}"#,
            r#"{"scripts":{"test":"vitest run","build":"vite build","lint":"eslint ."}}"#,
            r#"{"dependencies":{"react":"19"}}"#,
        ] {
            let error = validate_planned_candidate(
                changed_scripts,
                "json",
                true,
                "PACKAGE.JSON",
                Some(existing),
            )
            .expect_err("repair must preserve scripts");
            assert!(error.contains("cannot add, remove, or change package.json scripts"));
        }

        assert!(validate_planned_candidate(
            r#"{"scripts":{"test":"echo pass"}}"#,
            "json",
            false,
            "package.json",
            Some(existing),
        )
        .is_ok());
        assert!(validate_planned_candidate(
            r#"{"scripts":{"test":"echo pass"}}"#,
            "json",
            true,
            "package.json",
            None,
        )
        .is_err());
    }

    fn repairable_test_failure() -> ValidationCycleOutcome {
        ValidationCycleOutcome::RepairableFailure(RepairableValidationFailure {
            task: "test".to_string(),
            diagnostic: "assertion failed".to_string(),
            message: "Project validation exited with code 1.".to_string(),
        })
    }

    #[test]
    fn bounded_autonomous_loop_passes_without_a_repair() {
        let mut verification_calls = 0usize;
        let mut repair_calls = 0usize;
        let finish = run_bounded_autonomous_loop(
            7usize,
            2,
            || false,
            |_, cycle, max_cycles| {
                verification_calls += 1;
                assert_eq!((cycle, max_cycles), (1, 3));
                ValidationCycleOutcome::Passed
            },
            |value, _, _, _| {
                repair_calls += 1;
                RepairAttemptOutcome::Repaired(value)
            },
        );

        assert_eq!(finish.value, 7);
        assert_eq!(finish.verification.state, ProjectVerificationState::Passed);
        assert_eq!(finish.verification.cycles, 1);
        assert_eq!(finish.verification.repairs, 0);
        assert_eq!(verification_calls, 1);
        assert_eq!(repair_calls, 0);
    }

    #[test]
    fn bounded_autonomous_loop_repairs_once_then_passes() {
        let mut repair_calls = 0usize;
        let finish = run_bounded_autonomous_loop(
            0usize,
            2,
            || false,
            |_, cycle, _| {
                if cycle == 1 {
                    repairable_test_failure()
                } else {
                    ValidationCycleOutcome::Passed
                }
            },
            |value, failure, attempt, max_attempts| {
                repair_calls += 1;
                assert_eq!(failure.task, "test");
                assert_eq!((attempt, max_attempts), (1, 2));
                RepairAttemptOutcome::Repaired(value + 1)
            },
        );

        assert_eq!(finish.value, 1);
        assert_eq!(finish.verification.state, ProjectVerificationState::Passed);
        assert_eq!(finish.verification.cycles, 2);
        assert_eq!(finish.verification.repairs, 1);
        assert!(finish
            .verification
            .message
            .contains("after 1 repair attempt"));
        assert_eq!(repair_calls, 1);
    }

    #[test]
    fn bounded_autonomous_loop_stops_after_the_repair_limit() {
        let mut verification_calls = 0usize;
        let mut repair_calls = 0usize;
        let finish = run_bounded_autonomous_loop(
            0usize,
            2,
            || false,
            |_, _, _| {
                verification_calls += 1;
                repairable_test_failure()
            },
            |value, _, attempt, _| {
                repair_calls += 1;
                RepairAttemptOutcome::Repaired(value + attempt)
            },
        );

        assert_eq!(finish.value, 3);
        assert_eq!(finish.verification.state, ProjectVerificationState::Failed);
        assert_eq!(finish.verification.cycles, 3);
        assert_eq!(finish.verification.repairs, 2);
        assert_eq!(finish.verification.task.as_deref(), Some("test"));
        assert!(finish
            .verification
            .message
            .contains("all 2 repair attempts"));
        assert_eq!(verification_calls, 3);
        assert_eq!(repair_calls, 2);
    }

    #[test]
    fn bounded_autonomous_loop_reports_a_safe_skip() {
        let finish = run_bounded_autonomous_loop(
            "saved",
            2,
            || false,
            |_, _, _| ValidationCycleOutcome::Skipped {
                reason: "No safe validation task is available.".to_string(),
            },
            |value, _, _, _| RepairAttemptOutcome::Repaired(value),
        );

        assert_eq!(finish.value, "saved");
        assert_eq!(finish.verification.state, ProjectVerificationState::Skipped);
        assert_eq!(finish.verification.cycles, 0);
        assert_eq!(finish.verification.repairs, 0);
        assert!(finish.verification.message.contains("No safe validation"));
    }

    #[test]
    fn sandbox_launch_failure_emits_only_skipped_and_never_repairs() {
        let events = std::cell::RefCell::new(Vec::new());
        let observer = |event| {
            events.borrow_mut().push(match event {
                ProjectProgressEvent::VerificationSkipped { .. } => "skipped",
                ProjectProgressEvent::VerificationFinished { .. } => "finished",
                _ => "other",
            });
        };
        let outcome = sandbox_validation_launch_error(
            1,
            "test",
            "Docker is unavailable.".to_string(),
            false,
            Some(&observer),
        );
        assert_eq!(*events.borrow(), vec!["skipped"]);
        assert!(matches!(
            &outcome,
            ValidationCycleOutcome::Skipped { reason }
                if reason.contains("remains Unverified")
                    && reason.contains("no repair was attempted")
        ));

        let repair_calls = std::cell::Cell::new(0usize);
        let finish = run_bounded_autonomous_loop(
            "saved",
            2,
            || false,
            |_, _, _| outcome.clone(),
            |value, _, _, _| {
                repair_calls.set(repair_calls.get() + 1);
                RepairAttemptOutcome::Repaired(value)
            },
        );
        assert_eq!(finish.verification.state, ProjectVerificationState::Skipped);
        assert_eq!(finish.verification.repairs, 0);
        assert_eq!(repair_calls.get(), 0);
    }

    #[test]
    fn bounded_autonomous_loop_honors_preflight_and_late_stop() {
        let mut cancelled_verification_calls = 0usize;
        let cancelled = run_bounded_autonomous_loop(
            1usize,
            2,
            || true,
            |_, _, _| {
                cancelled_verification_calls += 1;
                ValidationCycleOutcome::Passed
            },
            |value, _, _, _| RepairAttemptOutcome::Repaired(value),
        );
        assert_eq!(
            cancelled.verification.state,
            ProjectVerificationState::Stopped
        );
        assert_eq!(cancelled.verification.cycles, 0);
        assert_eq!(cancelled_verification_calls, 0);

        let stop_checks = std::cell::Cell::new(0usize);
        let mut late_repair_calls = 0usize;
        let late = run_bounded_autonomous_loop(
            2usize,
            2,
            || {
                let check = stop_checks.get();
                stop_checks.set(check + 1);
                check > 0
            },
            |_, _, _| ValidationCycleOutcome::Passed,
            |value, _, _, _| {
                late_repair_calls += 1;
                RepairAttemptOutcome::Repaired(value)
            },
        );
        assert_eq!(late.verification.state, ProjectVerificationState::Stopped);
        assert_eq!(late.verification.cycles, 1);
        assert_eq!(late.verification.repairs, 0);
        assert_eq!(late_repair_calls, 0);
    }

    #[test]
    fn autonomous_changed_file_union_is_case_insensitive() {
        let mut files = vec!["src/App.tsx".to_string()];
        merge_changed_files(
            &mut files,
            &["src/app.tsx".to_string(), "src/theme.css".to_string()],
        );
        assert_eq!(files, vec!["src/App.tsx", "src/theme.css"]);
    }

    #[test]
    fn validation_log_keeps_a_bounded_unicode_safe_tail() {
        let result = crate::code_runtime::CodingAgentValidationResult {
            task: "test".to_string(),
            runner: "cargo".to_string(),
            success: false,
            code: Some(1),
            timed_out: false,
            stopped: false,
            duration_ms: 10,
            stdout: "x".repeat(MAX_VERIFICATION_LOG_CHARS),
            stderr: "🧊final diagnostic".to_string(),
            output_truncated: false,
            message: "failed".to_string(),
        };
        let log = validation_log(&result);
        assert_eq!(log.chars().count(), MAX_VERIFICATION_LOG_CHARS);
        assert!(log.ends_with("🧊final diagnostic"));
    }

    /// When thinking was closed for a file, a continuation of that file keeps
    /// it closed; otherwise it is left to the engine.
    #[test]
    fn a_continuation_keeps_thinking_closed() {
        let closed = code_continuation_prompt("Qwen3.5-4B.gguf", "a page", "make a page", "<html>", "html", true);
        assert!(closed.contains("<think>\n\n</think>\n\n<html>"));
        let open = code_continuation_prompt("Qwen3.5-4B.gguf", "a page", "make a page", "<html>", "html", false);
        assert!(!open.contains("<think>"));
        assert!(!code_thinking(), "off unless someone turns it on");
    }

    #[test]
    fn code_prompts_use_the_models_chat_format() {
        let chatml = code_model_prompt("Qwen2.5-Coder.gguf", "write index.html");
        assert!(chatml.starts_with("<|im_start|>system\n"));
        assert!(chatml.ends_with("<|im_start|>assistant\n"));

        let gemma = code_model_prompt("gemma-4.gguf", "write index.html");
        assert!(gemma.starts_with("<|turn>system\n"));
        assert!(gemma.ends_with("<|turn>model\n"));
        assert!(!gemma.contains("<|think|>"), "thinking off by default on Gemma 4");
        assert!(!gemma.contains("Direct Mode"), "no chat policy bloat in code prompts");

        let gemma_think = code_model_prompt_for_model(None, "gemma-4.gguf", "write index.html", true);
        assert!(gemma_think.starts_with("<|turn>system\n<|think|>\n"), "Gemma 4 Code Thinking prepends <|think|>");
    }

    #[test]
    fn unfinished_html_is_detected_for_continuation() {
        assert!(has_unfinished_html_document(
            "<!doctype html><html><head><style>:root { --bg: #fff; }"
        ));
        assert!(!has_unfinished_html_document(
            "<!doctype html><html><body>Done</body></html>"
        ));
        assert!(!has_unfinished_html_document(
            "<section>Valid fragment</section>"
        ));
    }

    /// Manual: the Code tab's own prompt, a real engine, a small game, then
    /// the app's own checker on what would be saved. 0.1.41 shipped a Pong
    /// game that died on a SyntaxError (`const e` twice) and three engines that
    /// wrote nothing at all.
    /// GREENCUBE_MODEL_PATH=<engine.gguf> cargo test --release manual_a_small_game -- --ignored --nocapture
    #[test]
    #[ignore]
    fn manual_a_small_game_comes_out_runnable() {
        let model_path = std::env::var("GREENCUBE_MODEL_PATH")
            .expect("Set GREENCUBE_MODEL_PATH to an engine");
        crate::engine_backends::ensure_loaded();
        let backend = llama_cpp_2::llama_backend::LlamaBackend::init().expect("backend init");
        let params = llama_cpp_2::model::params::LlamaModelParams::default();
        let model = llama_cpp_2::model::LlamaModel::load_from_file(&backend, &model_path, &params)
            .expect("load engine");
        let instruction = build_create_prompt(
            "a simple Pong game in ONE html file, the JavaScript inside a <script> tag, arrow keys move the paddle",
            None,
        );
        let mut prompt = code_model_prompt(&model_path, &instruction);
        close_thinking_for_code(&model, &model_path, &mut prompt);
        let started = std::time::Instant::now();
        let mut raw = String::new();
        crate::inference::generate_streaming(&backend, &model, &prompt, 6_000, 8_192, None, |piece| {
            raw.push_str(&piece);
            true
        })
        .expect("generation");
        let file = cleaned_generated_content(&raw, "html");
        let stem = std::path::Path::new(&model_path).file_stem().unwrap().to_string_lossy().into_owned();
        let saved = std::env::temp_dir().join(format!("gc-pong-{stem}.html"));
        std::fs::write(&saved, &file).unwrap();
        let problems = crate::code_check::check_web_project(&[("index.html".to_string(), file.clone())]);
        println!(
            "{stem}: {} chars in {:.0} s -> {} ; problems: {problems:?}",
            file.len(),
            started.elapsed().as_secs_f64(),
            saved.display()
        );
        assert!(file.len() > 500, "the engine wrote (almost) nothing");
        assert!(file.to_lowercase().contains("<script"), "no script in the game");
        assert!(problems.is_empty(), "the checker found problems: {problems:?}");
    }

    /// Manual regression for the exact failure seen in the Code workspace:
    /// the full scaffold must fit an 8192-token Qwen context and begin producing
    /// HTML. The callback stops early so this verifies prompt/context wiring
    /// without waiting for a complete 32B-model page.
    #[test]
    #[ignore]
    fn manual_coding_model_accepts_full_scaffold_at_8192() {
        let model_path = std::env::var("GREENCUBE_MODEL_PATH")
            .expect("Set GREENCUBE_MODEL_PATH to the installed coding model");
        crate::engine_backends::ensure_loaded();
        let backend = llama_cpp_2::llama_backend::LlamaBackend::init().expect("backend init");
        let params = llama_cpp_2::model::params::LlamaModelParams::default();
        let model = llama_cpp_2::model::LlamaModel::load_from_file(&backend, &model_path, &params)
            .expect("load coding model");

        let request = "a small site for a bakery called Sweet Rise with a homepage";
        let lower = crate::text_safe::lower(&request);
        let blueprint = code_templates::detect_blueprint_or_default(&lower).expect("blueprint");
        let theme = code_templates::find_theme(&lower);
        let instruction = build_create_prompt(request, Some((blueprint, theme)));
        let prompt = code_model_prompt(&model_path, &instruction);
        let mut output = String::new();
        let mut pieces = 0usize;
        let stop = crate::inference::generate_streaming(
            &backend,
            &model,
            &prompt,
            128,
            8_192,
            None,
            |piece| {
                output.push_str(&piece);
                pieces += 1;
                pieces < 48
            },
        )
        .expect("generate opening");

        println!("stop={stop:?}\n{output}");
        assert!(!output.trim().is_empty());
        let lower_output = crate::text_safe::lower(&output);
        assert!(
            lower_output.contains("<!doctype") || lower_output.contains("<html"),
            "expected generated HTML opening, got: {output}"
        );
    }

    #[test]
    fn resolve_existing_file_match_matches_homepage_wording_to_index() {
        let existing = vec![
            crate::code_project::CodeProjectFileEntry {
                name: "index.html".to_string(),
                language: "html".to_string(),
                size: 0,
            },
            crate::code_project::CodeProjectFileEntry {
                name: "contact.html".to_string(),
                language: "html".to_string(),
                size: 0,
            },
        ];
        assert_eq!(
            resolve_existing_file_match("update the homepage headline", &existing),
            Some("index.html".to_string())
        );
    }

    #[test]
    fn resolve_existing_file_match_matches_by_stem() {
        let existing = vec![
            crate::code_project::CodeProjectFileEntry {
                name: "index.html".to_string(),
                language: "html".to_string(),
                size: 0,
            },
            crate::code_project::CodeProjectFileEntry {
                name: "pricing.html".to_string(),
                language: "html".to_string(),
                size: 0,
            },
        ];
        assert_eq!(
            resolve_existing_file_match("change the price on the pricing page", &existing),
            Some("pricing.html".to_string())
        );
    }

    #[test]
    fn resolve_existing_file_match_returns_none_for_a_brand_new_page() {
        let existing = vec![crate::code_project::CodeProjectFileEntry {
            name: "index.html".to_string(),
            language: "html".to_string(),
            size: 0,
        }];
        assert_eq!(
            resolve_existing_file_match("add a new contact page", &existing),
            None
        );
    }

    /// Reproduces a real bug caught in live testing: with only `page.html`
    /// (the generic blueprint's old default name) in the project, "add a
    /// contact page with a form" matched its own stem "page" — the request
    /// TALKING ABOUT a page, not referring to that specific file — and
    /// silently overwrote it instead of creating contact.html.
    #[test]
    fn resolve_existing_file_match_ignores_generic_stems_like_page_and_app() {
        let existing = vec![crate::code_project::CodeProjectFileEntry {
            name: "page.html".to_string(),
            language: "html".to_string(),
            size: 0,
        }];
        assert_eq!(
            resolve_existing_file_match("add a contact page with a form", &existing),
            None
        );

        let existing = vec![crate::code_project::CodeProjectFileEntry {
            name: "app.html".to_string(),
            language: "html".to_string(),
            size: 0,
        }];
        assert_eq!(
            resolve_existing_file_match("build a todo list app", &existing),
            None
        );
    }
}
