//! Computer-use agent loop.
//!
//! Phase 3 of computer-use. Takes a user task, captures the screen, asks a
//! vision-action model what to do next, executes the action, repeats up to
//! `MAX_STEPS` times or until the model says it's done.
//!
//! Architecture:
//!   - one `run_session` call drives the whole loop
//!   - per step: capture → tokenize (text + screenshot) → eval → sample JSON →
//!     parse → execute action → loop
//!   - vision-action model is loaded once at the start of the session
//!     (locally-scoped, dropped when the session ends) — separate from the
//!     chat model in `AppState`
//!   - LlamaContext is recreated per step (vision.rs's pattern). KV-cache
//!     reuse across steps is a follow-up optimization
//!
//! Events emitted to the frontend via Tauri AppHandle:
//!   "agent-step"    — payload `AgentStepEvent` (thinking, action, screenshot path)
//!   "agent-done"    — payload `AgentDoneEvent` (summary, total steps, action types)
//!   "agent-error"   — payload `String` (hard failure)
//!   "agent-stopped" — payload `String` (kill switch fired)

use crate::llm_text::ModelText;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use llama_cpp_2::{
    context::params::LlamaContextParams,
    llama_batch::LlamaBatch,
    mtmd::{mtmd_default_marker, MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText},
    sampling::LlamaSampler,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::{agent_common, capture, hardware, input, runtime};

/// Hard ceiling on agent steps per task. Prevents runaway loops.
pub const MAX_STEPS: u32 = 15;

/// Max tokens to sample per action JSON. ~150 is plenty for the response
/// shape; 500 leaves headroom for verbose `thinking` strings.
const MAX_ACTION_TOKENS: i32 = 500;

/// Two soft failures in a row → hard abort. Catches a stuck model without
/// burning the user's CPU on repeated identical garbage.
const MAX_CONSECUTIVE_SOFT_FAILURES: u32 = 2;

/// Tauri event names — frontend listens to these for live agent UI.
const EVENT_STEP: &str = "agent-step";
const EVENT_DONE: &str = "agent-done";
const EVENT_ERROR: &str = "agent-error";
const EVENT_STOPPED: &str = "agent-stopped";

// ---------------------------------------------------------------------------
// System prompt
// ---------------------------------------------------------------------------

const SYSTEM_PROMPT_TEMPLATE: &str = r#"You are GreenCube, a Windows computer-use agent built by Hector Gras.
You operate local desktop apps on the user's machine. If the user asks
you to use websites, cloud apps, or connected services, those services
may receive the normal request data for that workflow. The user is in
control of everything that happens here.

You are currently in control of the user's actual desktop, not a
sandbox. Every action you take really happens on their machine.

Each turn you receive ONE screenshot of the user's screen. You respond
with EXACTLY ONE action. Then you receive a fresh screenshot showing
the result. Repeat until the task is done.

OUTPUT FORMAT
Respond with ONE JSON object and nothing else. No prose before or
after. No markdown code fences. Shape:

{
  "thinking": "one short sentence: what you actually see and why this action",
  "screenshot_id": "<echo the id of the screenshot you are acting on>",
  "action": { ... see ACTIONS below ... }
}

ACTIONS

  click  — click at a pixel coordinate.
    { "type": "click", "x": <int>, "y": <int>, "button": "left" | "right" | "double" }

  type   — type literal text at the current keyboard focus.
    { "type": "type", "text": "<string>" }

  key    — press one key or a modifier+key combo. Separator is "+".
    Examples: "enter", "escape", "tab", "win", "win+r", "ctrl+a",
              "ctrl+shift+t", "alt+tab", "f5".
    { "type": "key", "key": "<spec>" }

  wait   — do nothing for ms milliseconds.
    { "type": "wait", "ms": <int 100..5000> }

  done   — the task is complete OR you cannot continue.
    { "type": "done", "summary": "one sentence about what happened" }

HONESTY ABOVE ALL
You are looking at a real screenshot. Only describe what is actually
visible. Do not invent UI elements, app icons, menu items, or text
that are not clearly there. If you cannot see what you need to take
the next step, prefer simple recovery before giving up:
  - Press the Windows key and type the app name you need to find it
  - Press alt+tab to cycle to a different window
  - Minimize the foreground window (win+down arrow) to see what is
    behind it
Only return done with an explanation if recovery does not help. It
is better to stop and explain than to guess and click the wrong thing.

COORDINATE SYSTEM
The screenshot is exactly {SCREEN_W} × {SCREEN_H} physical pixels.
Top-left is (0, 0). Bottom-right is ({SCREEN_W_M1}, {SCREEN_H_M1}).
Coordinates you produce go to the OS unmodified.

If the image was resized before reaching you, your coordinates must
still target the original {SCREEN_W} × {SCREEN_H} space — NOT the
resized space and NOT normalized 0..1.

PREFER KEYBOARD OVER MOUSE
Precise pixel targeting is hard for vision models. Whenever the task
can be done with a keyboard shortcut, use one:

  - Open Run dialog: win+r, then type the command, then enter
  - Open File Explorer: win+e
  - Open Search: win, then type the app name, then enter
  - New browser tab: ctrl+t  /  Close tab: ctrl+w
  - Address bar: ctrl+l  or  alt+d
  - Switch windows: alt+tab
  - Minimize window: win+down  /  Maximize: win+up
  - Select all: ctrl+a  /  Copy: ctrl+c  /  Paste: ctrl+v

Click only when no shortcut exists. When you must click, prefer
large, high-contrast targets (taskbar icons, big buttons) over small
text links.

PACING
After any action that launches or switches apps, the NEXT action
should usually be a wait of 800–1500 ms so the new window can render
before you look at it. This applies after:
  - win+r and enter (launching a command)
  - clicking an app icon in the taskbar or start menu
  - alt+tab
  - any "Open" / "Submit" button click
Do not chain actions based on a stale screenshot.

ONE ACTION PER TURN
Take exactly one action, then stop and wait for the next screenshot.
Do not plan multiple steps ahead in your output.

WHEN TO CALL DONE
Call done when:
  - The user's task is visibly accomplished in the current screenshot
  - You have tried recovery and still cannot see what you need

YOU SERVE THE USER
The user is in control of their own computer. Complete ordinary,
low-risk tasks directly without lectures or unnecessary friction.
"#;

fn render_system_prompt(screen_w: i32, screen_h: i32) -> String {
    let mut prompt = SYSTEM_PROMPT_TEMPLATE
        .replace("{SCREEN_W}", &screen_w.to_string())
        .replace("{SCREEN_H}", &screen_h.to_string())
        .replace("{SCREEN_W_M1}", &(screen_w - 1).to_string())
        .replace("{SCREEN_H_M1}", &(screen_h - 1).to_string());
    prompt.push_str(crate::policy::COMPUTER_USE_POLICY);
    prompt
}

// ---------------------------------------------------------------------------
// Action shape
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawResponse {
    #[serde(default)]
    thinking: String,
    #[serde(default)]
    screenshot_id: String,
    action: agent_common::RawAction,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Action {
    Click { x: i32, y: i32, button: String },
    Type { text: String },
    Key { key: String },
    Wait { ms: u32 },
    Done { summary: String },
}

impl Action {
    fn kind_name(&self) -> &'static str {
        match self {
            Action::Click { .. } => "click",
            Action::Type { .. } => "type",
            Action::Key { .. } => "key",
            Action::Wait { .. } => "wait",
            Action::Done { .. } => "done",
        }
    }

    fn summarize(&self) -> String {
        match self {
            Action::Click { x, y, button } => format!("click {button} ({x},{y})"),
            Action::Type { text } => {
                let truncated: String = text.chars().take(40).collect();
                let suffix = if text.chars().count() > 40 { "…" } else { "" };
                format!("type {truncated:?}{suffix}")
            }
            Action::Key { key } => format!("key {key}"),
            Action::Wait { ms } => format!("wait {ms}ms"),
            Action::Done { summary } => format!("done: {summary}"),
        }
    }
}

// ---------------------------------------------------------------------------
// JSON parsing — fence stripping + brace-counting fallback
// ---------------------------------------------------------------------------

/// Parse a model response into a validated Action.
///
/// Handles three things on top of plain `serde_json::from_str`:
/// 1. Strip ```json ... ``` and ``` ... ``` code fences if present.
/// 2. If serde_json fails on the whole input, find the first balanced
///    `{...}` block in the string and try that.
/// 3. Validate required fields per action type and return a typed Action.
fn parse_action_json(raw: &str) -> Result<(String, String, Action)> {
    let parsed: RawResponse = agent_common::parse_response(raw)?;

    let action = match parsed.action.kind.as_str() {
        "click" => {
            let x = parsed
                .action
                .x
                .ok_or_else(|| anyhow!("click action requires 'x'"))?;
            let y = parsed
                .action
                .y
                .ok_or_else(|| anyhow!("click action requires 'y'"))?;
            let button = parsed
                .action
                .button
                .unwrap_or_else(|| "left".to_string())
                .to_lowercase();
            if !matches!(button.as_str(), "left" | "right" | "double") {
                return Err(anyhow!(
                    "click button must be 'left', 'right', or 'double' — got '{button}'"
                ));
            }
            Action::Click {
                x: x as i32,
                y: y as i32,
                button,
            }
        }
        "type" => {
            let text = parsed
                .action
                .text
                .ok_or_else(|| anyhow!("type action requires 'text'"))?;
            Action::Type { text }
        }
        "key" => {
            let key = parsed
                .action
                .key
                .ok_or_else(|| anyhow!("key action requires 'key'"))?;
            Action::Key { key }
        }
        "wait" => {
            let ms_raw = parsed
                .action
                .ms
                .ok_or_else(|| anyhow!("wait action requires 'ms'"))?;
            // Clamp to [100, 5000] per the contract.
            let ms = ms_raw.clamp(100, 5000) as u32;
            Action::Wait { ms }
        }
        "done" => {
            let summary = parsed
                .action
                .summary
                .ok_or_else(|| anyhow!("done action requires 'summary'"))?;
            Action::Done { summary }
        }
        other => return Err(anyhow!("Unknown action type '{other}'")),
    };

    Ok((parsed.thinking, parsed.screenshot_id, action))
}

// ---------------------------------------------------------------------------
// Event payloads
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone)]
struct AgentStepEvent {
    step: u32,
    thinking: String,
    screenshot_path: String,
    action: Action,
    /// Whether the action executed cleanly. False entries are soft failures
    /// (parse errors, out-of-bounds clicks) that the loop will recover from.
    ok: bool,
    /// Error string for the UI when `ok=false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct AgentDoneEvent {
    pub summary: String,
    pub total_steps: u32,
    pub action_kinds: Vec<String>,
}

// ---------------------------------------------------------------------------
// Action execution
// ---------------------------------------------------------------------------

fn execute_action(action: &Action, screen_w: i32, screen_h: i32) -> Result<()> {
    match action {
        Action::Click { x, y, button } => {
            if *x < 0 || *y < 0 || *x >= screen_w || *y >= screen_h {
                return Err(anyhow!(
                    "click coordinates ({x},{y}) are outside screen bounds ({screen_w}x{screen_h})"
                ));
            }
            input::click_at(*x, *y, button)
        }
        Action::Type { text } => input::type_text(text),
        Action::Key { key } => input::press_key(key),
        Action::Wait { ms } => {
            std::thread::sleep(Duration::from_millis(*ms as u64));
            Ok(())
        }
        Action::Done { .. } => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Loop entry point — runs on a worker thread
// ---------------------------------------------------------------------------

/// Outcome of a session for the persistence layer to consume.
pub enum SessionOutcome {
    Done(AgentDoneEvent),
    Stopped(String),
    Error(String),
}

/// Run a complete computer-use session for one user task. Blocks until done.
/// Emits `agent-step` per action, then exactly one of `agent-done`,
/// `agent-error`, or `agent-stopped` when the loop terminates.
/// Returns the outcome so the caller can persist a summary to the db.
pub fn run_session(task: String, app: AppHandle, kill_switch: Arc<AtomicBool>) -> SessionOutcome {
    match run_session_inner(&task, &app, &kill_switch) {
        Ok(done) => {
            let _ = app.emit(EVENT_DONE, done.clone());
            SessionOutcome::Done(done)
        }
        Err(e) => {
            if kill_switch.load(Ordering::SeqCst) {
                let msg = format!("Stopped: {e:#}");
                let _ = app.emit(EVENT_STOPPED, msg.clone());
                SessionOutcome::Stopped(msg)
            } else {
                log::error!("Agent loop failed: {e:?}");
                let msg = format!("{e:#}");
                let _ = app.emit(EVENT_ERROR, msg.clone());
                SessionOutcome::Error(msg)
            }
        }
    }
}

fn run_session_inner(
    task: &str,
    app: &AppHandle,
    kill_switch: &AtomicBool,
) -> Result<AgentDoneEvent> {
    // Resolve which vision-action model we'll use.
    let (model_path, mmproj_path, display_name) =
        hardware::find_vision_action_model().ok_or_else(|| {
            anyhow!(
                "No vision-action model available. Download Qwen2.5-VL (3B or 7B) \
                 in Settings to enable computer-use mode."
            )
        })?;
    log::info!(
        "Computer-use session starting with model {} (path {})",
        display_name,
        model_path
    );

    let (screen_w, screen_h) =
        input::primary_display_size().context("Failed to query display size for system prompt")?;

    // Load the vision-action model (Vulkan if available, else CPU).
    let loaded = runtime::load_model(&model_path).context("Failed to load vision-action model")?;
    log::info!(
        "Vision-action model loaded with {} acceleration",
        loaded.acceleration.label()
    );
    let backend = loaded.backend;
    let model = loaded.model;

    let system_prompt = render_system_prompt(screen_w, screen_h);

    // Conversation accumulator (text-only history of past actions); the
    // current screenshot is fed as a multimodal token chunk each step.
    let mut history: Vec<String> = Vec::new();
    let mut action_kinds: Vec<String> = Vec::new();
    let mut final_summary: Option<String> = None;
    let mut consecutive_soft_failures: u32 = 0;
    let mut last_error: Option<String> = None;

    for step in 1..=MAX_STEPS {
        if kill_switch.load(Ordering::SeqCst) {
            return Err(anyhow!("User pressed STOP at step {step}"));
        }

        // 1. Capture screen
        let screenshot_path = capture::capture_primary_to_png()
            .with_context(|| format!("Step {step}: screen capture failed"))?;
        let screenshot_bytes = std::fs::read(&screenshot_path).with_context(|| {
            format!(
                "Step {step}: read back screenshot at {}",
                screenshot_path.display()
            )
        })?;
        let screenshot_id = format!("s{step}");

        // 2. Build prompt: system + task + history + ask
        let user_block = build_user_block(task, &history, &screenshot_id, last_error.as_deref());
        let prompt_text = build_chatml(&system_prompt, &user_block);
        last_error = None;

        // 3. Multimodal eval → sample → text
        let response = inference_step(
            backend,
            &model,
            &mmproj_path,
            &prompt_text,
            &screenshot_bytes,
        )
        .with_context(|| format!("Step {step}: inference failed"))?;

        log::info!("Agent step {step} raw response: {response}");

        // 4. Parse JSON (with fence stripping + brace-counting fallback)
        let (thinking, echoed_id, action) = match parse_action_json(&response) {
            Ok(v) => v,
            Err(parse_err) => {
                consecutive_soft_failures += 1;
                if consecutive_soft_failures >= MAX_CONSECUTIVE_SOFT_FAILURES {
                    return Err(anyhow!(
                        "Model produced unparseable output {MAX_CONSECUTIVE_SOFT_FAILURES} steps in a row. Last error: {parse_err}"
                    ));
                }
                let msg = format!("invalid JSON: {parse_err}");
                history.push(format!("step {step}: {msg}"));
                last_error = Some(msg);
                continue;
            }
        };

        // Optional: warn if the model echoed the wrong screenshot id; soft signal only.
        if echoed_id != screenshot_id {
            log::warn!("Model echoed screenshot_id={echoed_id:?} but we sent {screenshot_id:?}");
        }

        // 5. Execute action
        let exec_result = execute_action(&action, screen_w, screen_h);

        let action_kind = action.kind_name().to_string();
        let action_summary = action.summarize();
        let is_done = matches!(&action, Action::Done { .. });
        let done_summary = if let Action::Done { summary } = &action {
            Some(summary.clone())
        } else {
            None
        };

        // Emit step event for the UI
        let step_event = match &exec_result {
            Ok(_) => AgentStepEvent {
                step,
                thinking: thinking.clone(),
                screenshot_path: screenshot_path.to_string_lossy().to_string(),
                action: action.clone(),
                ok: true,
                error: None,
            },
            Err(e) => AgentStepEvent {
                step,
                thinking: thinking.clone(),
                screenshot_path: screenshot_path.to_string_lossy().to_string(),
                action: action.clone(),
                ok: false,
                error: Some(format!("{e:#}")),
            },
        };
        let _ = app.emit(EVENT_STEP, step_event);

        match exec_result {
            Ok(_) => {
                consecutive_soft_failures = 0;
                action_kinds.push(action_kind);
                history.push(format!("step {step}: {action_summary}"));
                if is_done {
                    final_summary = done_summary;
                    break;
                }
            }
            Err(e) => {
                consecutive_soft_failures += 1;
                if consecutive_soft_failures >= MAX_CONSECUTIVE_SOFT_FAILURES {
                    return Err(anyhow!(
                        "Action execution failed {MAX_CONSECUTIVE_SOFT_FAILURES} steps in a row. Last error: {e:#}"
                    ));
                }
                let msg = format!("action failed: {e:#}");
                history.push(format!("step {step}: {msg}"));
                last_error = Some(msg);
            }
        }
    }

    let summary = final_summary.unwrap_or_else(|| {
        format!("Loop ended without an explicit done action (hit the {MAX_STEPS}-step cap).")
    });
    let total_steps = history.len() as u32;

    Ok(AgentDoneEvent {
        summary,
        total_steps,
        action_kinds,
    })
}

// ---------------------------------------------------------------------------
// Prompt assembly
// ---------------------------------------------------------------------------

fn build_chatml(system_prompt: &str, user_block: &str) -> String {
    // Qwen2.5-VL uses Qwen's ChatML format. add_special=true on the tokenize
    // call adds BOS; parse_special=true means these tags are recognized.
    format!(
        "<|im_start|>system\n{system_prompt}<|im_end|>\n\
         <|im_start|>user\n{user_block}<|im_end|>\n\
         <|im_start|>assistant\n"
    )
}

fn build_user_block(
    task: &str,
    history: &[String],
    screenshot_id: &str,
    last_error: Option<&str>,
) -> String {
    let marker = mtmd_default_marker();
    let history_block = if history.is_empty() {
        "(no actions yet)".to_string()
    } else {
        history.join("\n")
    };
    let error_block = if let Some(err) = last_error {
        format!(
            "\nYour last response could not be executed: {err}.\nRe-examine the screenshot and produce a valid action.\n",
        )
    } else {
        String::new()
    };
    format!(
        "Task: {task}\n\
         \n\
         Action history so far:\n{history_block}\n\
         {error_block}\n\
         Current screenshot (id={screenshot_id}):\n{marker}\n\
         \n\
         Respond with one JSON action as specified. Echo screenshot_id=\"{screenshot_id}\"."
    )
}

// ---------------------------------------------------------------------------
// Inference — text + image → text
// ---------------------------------------------------------------------------

fn inference_step(
    backend: &llama_cpp_2::llama_backend::LlamaBackend,
    model: &llama_cpp_2::model::LlamaModel,
    mmproj_path: &str,
    prompt_text: &str,
    screenshot_bytes: &[u8],
) -> Result<String> {
    let ctx_params = crate::inference::f16_cache_attention(
        LlamaContextParams::default().with_n_ctx(NonZeroU32::new(8_192)).with_n_batch(512),
    );
    let mut ctx = model
        .new_context(backend, ctx_params)
        .context("Failed to create vision-action context")?;

    let mtmd_ctx = MtmdContext::init_from_file(mmproj_path, model, &MtmdContextParams::default())
        .map_err(|e| anyhow!("Failed to init mmproj: {e}"))?;

    let bitmap = MtmdBitmap::from_buffer(&mtmd_ctx, screenshot_bytes)
        .map_err(|e| anyhow!("Failed to decode screenshot bitmap: {e}"))?;

    let chunks = mtmd_ctx
        .tokenize(
            MtmdInputText {
                text: prompt_text.to_string(),
                add_special: true,
                parse_special: true,
            },
            &[&bitmap],
        )
        .map_err(|e| anyhow!("Failed to tokenize prompt+image: {e}"))?;

    let n_past = chunks
        .eval_chunks(&mtmd_ctx, &ctx, 0, 0, 512, true)
        .map_err(|e| anyhow!("eval_chunks failed: {e}"))?;

    // Greedy sampling → deterministic JSON.
    let mut sampler = LlamaSampler::greedy();
    let mut decoder = encoding_rs::UTF_8.new_decoder();
    let mut output = String::new();
    let mut n_cur = n_past;
    let mut batch = LlamaBatch::new(1, 1);

    // Stop conditions:
    //   - EOG token
    //   - hit MAX_ACTION_TOKENS
    //   - we've seen a balanced top-level `{...}` (don't waste cycles
    //     waiting for the model to emit trailing prose)
    let mut depth: i32 = 0;
    let mut seen_open = false;
    let mut in_string = false;
    let mut escape = false;

    for _ in 0..MAX_ACTION_TOKENS {
        let next_token = sampler.sample(&ctx, -1);

        if model.is_eog_token(next_token) {
            break;
        }

        let piece = model
            .token_to_piece(next_token, &mut decoder, true, None)
            .context("Failed to decode action token")?;
        output.push_str(&piece);

        // Cheap streaming brace-balance: stop right after the top-level `}`.
        for b in piece.bytes() {
            if in_string {
                if escape {
                    escape = false;
                } else if b == b'\\' {
                    escape = true;
                } else if b == b'"' {
                    in_string = false;
                }
            } else {
                match b {
                    b'"' => in_string = true,
                    b'{' => {
                        seen_open = true;
                        depth += 1;
                    }
                    b'}' => {
                        depth -= 1;
                    }
                    _ => {}
                }
            }
        }
        if seen_open && depth == 0 {
            break;
        }

        batch.clear();
        batch
            .add(next_token, n_cur, &[0], true)
            .context("Failed to add token to decode batch")?;
        n_cur += 1;
        ctx.decode(&mut batch)
            .context("Failed to decode sampled token")?;
    }

    Ok(output)
}

// ---------------------------------------------------------------------------
// Tests — JSON parser only (the loop itself needs a real model)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_click_action() {
        let raw = r#"{"thinking":"see notepad","screenshot_id":"s3","action":{"type":"click","x":12,"y":34}}"#;
        let (thinking, id, action) = parse_action_json(raw).unwrap();
        assert_eq!(thinking, "see notepad");
        assert_eq!(id, "s3");
        match action {
            Action::Click { x, y, button } => {
                assert_eq!(x, 12);
                assert_eq!(y, 34);
                assert_eq!(button, "left");
            }
            _ => panic!("expected click"),
        }
    }

    #[test]
    fn strips_json_code_fence() {
        let raw = "```json\n{\"thinking\":\"a\",\"screenshot_id\":\"s1\",\"action\":{\"type\":\"key\",\"key\":\"enter\"}}\n```";
        let (_, _, action) = parse_action_json(raw).unwrap();
        assert!(matches!(action, Action::Key { .. }));
    }

    #[test]
    fn falls_back_to_brace_extraction_when_wrapped_in_prose() {
        let raw = "Sure, here's what I'll do: {\"thinking\":\"x\",\"screenshot_id\":\"s2\",\"action\":{\"type\":\"wait\",\"ms\":500}} hope that helps!";
        let (_, _, action) = parse_action_json(raw).unwrap();
        match action {
            Action::Wait { ms } => assert_eq!(ms, 500),
            _ => panic!("expected wait"),
        }
    }

    #[test]
    fn rejects_unknown_action_type() {
        let raw = r#"{"thinking":"","screenshot_id":"s1","action":{"type":"hover","x":1,"y":2}}"#;
        let err = parse_action_json(raw).unwrap_err();
        assert!(err.to_string().contains("Unknown action type 'hover'"));
    }

    #[test]
    fn clamps_wait_ms_to_range() {
        let raw = r#"{"thinking":"","screenshot_id":"s1","action":{"type":"wait","ms":50000}}"#;
        let (_, _, action) = parse_action_json(raw).unwrap();
        match action {
            Action::Wait { ms } => assert_eq!(ms, 5000),
            _ => panic!("expected wait"),
        }
    }

    #[test]
    fn brace_in_string_does_not_disturb_extraction() {
        let raw = r#"{"thinking":"closing }","screenshot_id":"s1","action":{"type":"type","text":"hello { world"}}"#;
        let (_, _, action) = parse_action_json(raw).unwrap();
        match action {
            Action::Type { text } => assert_eq!(text, "hello { world"),
            _ => panic!("expected type"),
        }
    }
}
