//! Computer-use agent loop — UIA mode.
//!
//! Phase 3' of computer-use. Runs on any laptop (no GPU needed) because the
//! input is the active window's accessibility tree, not pixels. Uses the
//! existing chat model from `hardware::find_model_pair()` rather than a
//! dedicated vision-action model.
//!
//! Architecture mirrors agent.rs (vision mode):
//!   - one `run_session` call drives the whole loop
//!   - per step: capture view → tokenize text → eval → sample JSON →
//!     parse → resolve target id → execute action → loop
//!   - chat model loaded once, dropped when session ends
//!   - text-only inference (no MTMD), greedy sampling, streaming
//!     brace-balance stop
//!
//! Events emitted to the frontend via Tauri AppHandle:
//!   "agent-step"    — payload `AgentStepEvent` (thinking, action, view text)
//!   "agent-done"    — payload `AgentDoneEvent`
//!   "agent-error"   — payload `String`
//!   "agent-stopped" — payload `String`

use crate::llm_text::ModelText;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use llama_cpp_2::{
    context::params::LlamaContextParams, llama_batch::LlamaBatch, model::AddBos,
    sampling::LlamaSampler,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use windows::Win32::UI::Accessibility::IUIAutomationElement;

use crate::{agent_common, agent_kv_cache, app_launch, commands, uia};

/// Hard ceiling on agent INFERENCES per task. Each inference can batch many
/// actions, so 30 inferences is comfortably enough for multi-app workflows
/// (the agent loop tracks this in `step`, not action count). Safety net,
/// not a budget — the 2-consecutive-failure abort below is what catches
/// genuinely stuck loops.
pub const MAX_STEPS: u32 = 30;

/// Per-inference sampling cap. A batched plan with 10+ actions can easily
/// hit ~400-800 tokens; 1500 leaves headroom for verbose reasoning AND big
/// batches without runaway generation.
const MAX_ACTION_TOKENS: i32 = 1500;

/// Three consecutive soft failures → hard abort. One more retry cycle than
/// the previous limit of 2, so exploration tasks that need to try a couple
/// of approaches don't dead-end.
const MAX_CONSECUTIVE_SOFT_FAILURES: u32 = 3;
/// Abort if the model emits the same action this many steps in a row.
const MAX_IDENTICAL_ACTIONS: u32 = 3;

const EVENT_STEP: &str = "agent-step";
const EVENT_DONE: &str = "agent-done";
const EVENT_ERROR: &str = "agent-error";
const EVENT_STOPPED: &str = "agent-stopped";

// ---------------------------------------------------------------------------
// System prompt
// ---------------------------------------------------------------------------

const SYSTEM_PROMPT: &str = r#"You are GreenCube, a Windows computer-use agent built by Hector Gras.
You operate local desktop apps on the user's machine. If the user asks
you to use websites, cloud apps, or connected services, those services
may receive the normal request data for that workflow. The user is in
control of everything that happens here.

You are currently in control of the user's actual desktop, not a
sandbox. Every action you take really happens on their machine.

Each turn you receive a STRUCTURED VIEW of the active window's
accessible control tree, NOT a screenshot. Each line is one UI
element, indented by nesting depth.

The FIRST token on every element line IS that element's id — a short
code like W7a3f / B0d0f / E2bc1 / Ob2e1 / t22e8. The leading letter
can be ANYTHING (it encodes the control type: O=Document, t=TabItem,
x=Text, P=Pane, …) — it is still a real, usable id. After the id comes
the ControlType (Window / Button / Edit / Document / ...) and the Name
in quotes. When an element has no name, only its id and ControlType
appear.

ADDRESSING ELEMENTS — read this carefully:
ALWAYS prefer the id-based actions (click, set_value, focus, read_text,
scroll) using the element's id token exactly as shown. The id is always
present — never say "the id is not given." So to write into
  Ob2e1 Document "Text editor" can=[type,set_value]
emit  {"type":"set_value","target":"Ob2e1","text":"hi"}  — NOT by name.
Use the _by_name forms ONLY for elements not in the current view (e.g.
standard Calculator buttons). If you do use a _by_name form, the target
must be the element's FULL Name EXACTLY as quoted ("Text editor", not
"Text") — a partial or guessed name will not resolve.

Some elements end with can=[...] — the ONLY action verbs that element
actually supports (e.g. can=[click], can=[type,set_value]). This is
derived from the element's real capabilities, not a guess.

CRITICAL: pick an action for an element ONLY if that verb is in the
element's can=[...] list. To enter text, target an element whose list
includes set_value (use set_value) or type (focus it, then type). A
"Text" / StatusBar element showing things like "Line 1, Column 3" is a
read-only label — it has no set_value/type and you must NOT target it
to write. The real editable area is usually an Edit or Document element
with set_value or type in its can=[...].

EXAMPLE VIEW

W7a3f Window "Calculator"
  Gadf1 Group "Number pad"
    B8d40 Button "Seven" can=[click]
    Bbfa2 Button "Eight" can=[click]
  B8cec Button "Equals" can=[click]
  E2bc1 Edit "Display" can=[type,set_value]

You respond with ONE OR MORE actions to execute in sequence, then
wait for a fresh view.


OUTPUT FORMAT
Respond with ONE JSON object and nothing else. No prose before or
after. No markdown code fences. Shape:

{
  "thinking": "brief — what you see and what you're about to do",
  "view_id": "<echo the id of the view you are acting on>",
  "actions": [ { ... }, { ... }, ... ]
}

The "actions" array can contain one or many actions. Each action is
one JSON object from the ACTIONS list below.


ACTIONS

  click            — invoke an element from THIS view by id.
    { "type": "click", "target": "<element id>" }

  click_by_name    — invoke an element by its Name property, resolved
                     against the LIVE foreground window at execution
                     time. Use this when you are confident the named
                     element will exist when the action runs (e.g.,
                     standard Calculator buttons, standard menu items)
                     and you don't need to verify the view first.
    { "type": "click_by_name", "target": "<element Name>" }

  set_value        — set the text of an Edit field by id from this view.
    { "type": "set_value", "target": "<element id>", "text": "<string>" }

  set_value_by_name — set the text of an Edit by Name (resolved live).
    { "type": "set_value_by_name", "target": "<Name>", "text": "<string>" }

  focus            — set keyboard focus on an element from this view.
    { "type": "focus", "target": "<element id>" }

  focus_by_name    — set focus on an element by Name (resolved live).
    { "type": "focus_by_name", "target": "<Name>" }

  type             — type literal text at the current keyboard focus.
                     Prefer set_value / set_value_by_name on Edit fields.
    { "type": "type", "text": "<string>" }

  key              — press one key or a modifier+key combo. Separator "+".
    Examples: "enter", "escape", "tab", "win", "win+r", "ctrl+a",
              "ctrl+s", "alt+tab", "f5".
    { "type": "key", "key": "<spec>" }

  scroll           — scroll an element by id.
    { "type": "scroll", "target": "<element id>",
      "direction": "up" | "down" | "left" | "right", "amount": <int> }

  read_text        — read the current text of an element by id. The
                     value appears at the top of your NEXT view as
                     "Last read of <id>: <text>".
    { "type": "read_text", "target": "<element id>" }

  wait             — pause for ms milliseconds. Use after launching an
                     app or after Enter on a dialog so the new UI can
                     render before the next action runs.
    { "type": "wait", "ms": <int 100..5000> }

  done             — the task is complete OR you cannot continue.
    { "type": "done", "summary": "one sentence about what happened" }


WHEN TO BATCH
The actions array exists to save round-trips for routine workflows
you already know how to do.

  GOOD batch (one inference, many actions):
    Task: "open Calculator and compute 7 × 8"
    {
      "thinking": "Standard Calculator open-and-compute workflow.",
      "view_id": "v1",
      "actions": [
        {"type": "key", "key": "win+r"},
        {"type": "wait", "ms": 500},
        {"type": "type", "text": "calc"},
        {"type": "key", "key": "enter"},
        {"type": "wait", "ms": 1500},
        {"type": "click_by_name", "target": "Seven"},
        {"type": "click_by_name", "target": "Multiply by"},
        {"type": "click_by_name", "target": "Eight"},
        {"type": "click_by_name", "target": "Equals"},
        {"type": "wait", "ms": 300},
        {"type": "done", "summary": "Computed 7 × 8 = 56."}
      ]
    }
  All actions target elements whose presence is predictable from
  general knowledge of Calculator. No view re-check needed mid-batch.

  BAD batch (don't do this):
    Task: "save this document as report.txt to a folder named today"
    -- Don't batch through the Save As dialog. You haven't seen it
       yet, you don't know which Edit is the filename field, you
       don't know how Desktop is laid out in this user's file tree.
    -- Do batch: just the open: ctrl+s, wait. Then see the dialog,
       then plan again.

  When in doubt, batch SHORTER. One action is always safe.

The executor stops the batch on the first failure and shows you a
fresh view + which action failed, so you can re-plan. So a wrong
guess wastes one batch, not the whole task.


TARGETING

  by view id (e.g. "target": "B7a3f")
    Use when the element is visible in THIS view. Stable across
    turns — if the element survives between views, its id stays
    the same.

  by Name (click_by_name etc.)
    Use when you're confident the named element will exist in the
    foreground window at execution time, even if you haven't seen
    it yet. Resolved by exact Name match against the live tree.
    Case-sensitive.

Never invent ids. Never use pixel coordinates.

If the element you want is NOT in the view AND you can't predict
its Name, the action you need first is one that surfaces it:
clicking a MenuItem to open a menu, pressing alt+tab to switch
windows, pressing win to open Start, minimizing the foreground
window with win+down.


PREFER STRUCTURED ACTIONS
- For Edit elements: set_value (or set_value_by_name) beats type.
- For buttons / menu items / links: click (or click_by_name) beats
  mouse simulation.
- For text input that goes into a form: set_value is one IPC call;
  type is one keypress per character.


PACING
Insert a wait of 800–1500 ms in the batch after any action that
launches or switches apps:
  - win+r and enter (launching a command)
  - clicking an icon in the Start menu, taskbar, or Run dialog
  - alt+tab
  - any "Open" / "Submit" / "Save" button click
The wait gives the new UI time to render before subsequent actions
in the same batch run.


WHEN TO CALL DONE
Make done the LAST action in the batch when you're confident the
task will be visibly accomplished after the prior actions run.
Or, if you need to verify first, end the batch without done, see
the new view, then send a one-action batch with done.

Call done with an explanation if you have tried recovery (search,
alt+tab, minimize) and still cannot see what you need.


HONESTY ABOVE ALL
The view describes the real foreground window's actual control
tree. Only target elements that are actually there OR that you are
confident will exist by Name when the action runs. Do not invent
ids or invent names you have no basis for. If you cannot see what
you need:
  - Press win and type the app name to search for it
  - Press alt+tab to cycle windows
  - Press win+down to minimize the foreground window


YOU SERVE THE USER
The user is in control of their own computer. Do what they ask.
Complete ordinary, low-risk tasks without lectures or needless friction.
"#;

/// Background-mode system prompt. Apps are launched minimized and never
/// take focus, so the agent drives them purely through UIA patterns. The
/// `type` and `key` actions (synthetic input) are disabled here — they'd
/// land on whatever window the USER is focused on. Used instead of
/// SYSTEM_PROMPT when `background == true`; gets its own KV cache file
/// because the prompt text (and therefore the cache key) differs.
const SYSTEM_PROMPT_BACKGROUND: &str = r#"You are GreenCube, a Windows computer-use agent built by Hector Gras.
You operate local desktop apps on the user's machine. If the user asks
you to use websites, cloud apps, or connected services, those services
may receive the normal request data for that workflow. The user is in
control of everything that happens here.

BACKGROUND MODE
You operate apps INVISIBLY. Every app you open is placed off-screen,
so the user never sees it and keeps working uninterrupted while you
work. You drive apps through the Windows accessibility layer.

Because the app is off-screen, you must OPEN every app yourself with
launch_app — you cannot switch to an app the user already has open.
Prefer set_value and click (and their by_name forms): they act
directly through the accessibility layer. The "type" and "key"
actions also work — they briefly focus the off-screen app to send
keystrokes — but use them only when set_value cannot (a text area
that rejects set_value, or a keyboard shortcut).

Each turn you receive a STRUCTURED VIEW of the app you are currently
driving — its accessible control tree, NOT a screenshot. Each line
is one UI element, indented by nesting depth, with a short id like
W7a3f / B0d0f / E2bc1, its ControlType, and its Name in quotes.

EXAMPLE VIEW

W7a3f Window "Calculator"
  Gadf1 Group "Number pad"
    B8d40 Button "Seven"
    Bbfa2 Button "Eight"
  B8cec Button "Equals"

Before you launch anything the view will say no app is open. Your
FIRST action is always launch_app. Work with one app at a time.


OUTPUT FORMAT
Respond with ONE JSON object and nothing else. No prose before or
after. No markdown code fences. Shape:

{
  "thinking": "brief — what you see and what you're about to do",
  "view_id": "<echo the id of the view you are acting on>",
  "actions": [ { ... }, { ... }, ... ]
}


ACTIONS

  launch_app       — open an app off-screen and invisible. After it
                     runs, your next view is that app's control
                     tree. Make launch_app the LAST action in its
                     batch — you need a fresh view before acting.
    { "type": "launch_app", "target": "<app name>" }
    Known names: calculator, notepad, wordpad, paint, explorer,
    settings, cmd, snipping tool. Any other name is launched as-is
    (an exe on PATH or a registered app).

  click            — invoke an element from THIS view by id.
    { "type": "click", "target": "<element id>" }

  click_by_name    — invoke an element by its Name property, resolved
                     against the app you are driving at execution
                     time. Use for elements you are confident exist
                     (standard buttons, menu items).
    { "type": "click_by_name", "target": "<element Name>" }

  set_value        — set the text of an Edit field by id from this view.
    { "type": "set_value", "target": "<element id>", "text": "<string>" }

  set_value_by_name — set the text of an Edit by Name (resolved live).
    { "type": "set_value_by_name", "target": "<Name>", "text": "<string>" }

  focus            — set keyboard focus on an element by id.
    { "type": "focus", "target": "<element id>" }

  focus_by_name    — set focus on an element by Name (resolved live).
    { "type": "focus_by_name", "target": "<Name>" }

  scroll           — scroll an element by id.
    { "type": "scroll", "target": "<element id>",
      "direction": "up" | "down" | "left" | "right", "amount": <int> }

  read_text        — read the current text of an element by id. The
                     value appears at the top of your NEXT view as
                     "Last read of <id>: <text>".
    { "type": "read_text", "target": "<element id>" }

  type             — type literal text at the keyboard focus. Prefer
                     set_value on Edit fields; use type for text
                     areas where set_value fails.
    { "type": "type", "text": "<string>" }

  key              — press one key or a modifier+key combo, separator
                     "+". Examples: "enter", "tab", "ctrl+s", "ctrl+a".
    { "type": "key", "key": "<spec>" }

  wait             — pause for ms milliseconds. Use after launch_app
                     so the app has time to render.
    { "type": "wait", "ms": <int 100..5000> }

  done             — the task is complete OR you cannot continue.
    { "type": "done", "summary": "one sentence about what happened" }


WHEN TO BATCH
The actions array saves round-trips for routine workflows.

  GOOD batch:
    Task: "open Calculator and compute 7 × 8"
    Step 1 — { "actions": [ {"type":"launch_app","target":"calculator"} ] }
    Step 2 (after the app's view arrives) —
    {
      "thinking": "Calculator is open. Run the computation.",
      "view_id": "v2",
      "actions": [
        {"type": "click_by_name", "target": "Seven"},
        {"type": "click_by_name", "target": "Multiply by"},
        {"type": "click_by_name", "target": "Eight"},
        {"type": "click_by_name", "target": "Equals"},
        {"type": "done", "summary": "Computed 7 × 8 = 56."}
      ]
    }

  launch_app always ends a batch — the view changes to the new app,
  so you must see it before planning further.

  When in doubt, batch SHORTER. One action is always safe. The
  executor stops a batch on the first failure and shows you a fresh
  view, so a wrong guess wastes one batch, not the whole task.


TARGETING

  by view id (e.g. "target": "E2bc1")
    An element id is the short token at the START of a view line —
    a letter followed by 4 hex digits, like W7a3f or E2bc1. It is
    NOT the quoted Name and NOT the window title. Use ids only for
    elements visible in THIS view.

  by Name (click_by_name etc.)
    Use when you're confident the named element exists in the app
    you are driving. Resolved by exact, case-sensitive Name match.

Never invent ids. Never use pixel coordinates. If you are unsure of
an element's id, use the by_name form with its exact quoted Name.


PREFER STRUCTURED ACTIONS
- For Edit elements: set_value / set_value_by_name.
- For buttons / menu items / links: click / click_by_name.


PACING
Put a wait of 1000–2000 ms as the FIRST action of the batch right
after a launch_app's view arrives — a freshly launched app needs a
moment to finish building its UI tree.


WHEN TO CALL DONE
Make done the LAST action in the batch when you're confident the
task will be visibly accomplished after the prior actions run. Or
end the batch without done, see the new view, then send a
one-action batch with done.

Call done with an explanation if you have tried and still cannot
see or reach what you need.


HONESTY ABOVE ALL
The view describes the real control tree of the app you launched.
Only target elements that are actually there OR that you are
confident exist by Name. Do not invent ids or names.


YOU SERVE THE USER
The user is in control of their own computer. Do what they ask.
Complete ordinary, low-risk tasks without lectures or needless friction.
"#;

// ---------------------------------------------------------------------------
// Action shape
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawResponse {
    #[serde(default)]
    thinking: String,
    #[serde(default)]
    view_id: String,
    /// Preferred shape: a sequence of actions the model is confident enough
    /// to commit to without re-checking the view between each.
    #[serde(default)]
    actions: Vec<agent_common::RawAction>,
    /// Backward-compatible single-action shape. If the model emits this
    /// instead of `actions`, we wrap it in a one-element list.
    #[serde(default)]
    action: Option<agent_common::RawAction>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiaAction {
    // View-id targeting — uses an element id from the most recent view.
    Focus {
        target: String,
    },
    Click {
        target: String,
    },
    SetValue {
        target: String,
        text: String,
    },
    // Semantic name targeting — resolves the target by Name property at
    // execution time, searching the live foreground window. Lets the model
    // plan batches without per-step view captures.
    FocusByName {
        target: String,
    },
    ClickByName {
        target: String,
    },
    SetValueByName {
        target: String,
        text: String,
    },
    // View-independent actions
    Type {
        text: String,
    },
    Key {
        key: String,
    },
    Scroll {
        target: String,
        direction: String,
        amount: u32,
    },
    ReadText {
        target: String,
    },
    Wait {
        ms: u32,
    },
    Done {
        summary: String,
    },
    /// Background mode only — launch an app minimized + unfocused, so it
    /// runs invisibly. After this, the view switches to that app's tree.
    LaunchApp {
        name: String,
    },
}

impl UiaAction {
    fn kind_name(&self) -> &'static str {
        match self {
            UiaAction::Focus { .. } => "focus",
            UiaAction::Click { .. } => "click",
            UiaAction::SetValue { .. } => "set_value",
            UiaAction::FocusByName { .. } => "focus_by_name",
            UiaAction::ClickByName { .. } => "click_by_name",
            UiaAction::SetValueByName { .. } => "set_value_by_name",
            UiaAction::Type { .. } => "type",
            UiaAction::Key { .. } => "key",
            UiaAction::Scroll { .. } => "scroll",
            UiaAction::ReadText { .. } => "read_text",
            UiaAction::Wait { .. } => "wait",
            UiaAction::Done { .. } => "done",
            UiaAction::LaunchApp { .. } => "launch_app",
        }
    }

    fn summarize(&self) -> String {
        let preview = |text: &str| -> String {
            let head: String = text.chars().take(40).collect();
            let suffix = if text.chars().count() > 40 { "…" } else { "" };
            format!("{head:?}{suffix}")
        };
        match self {
            UiaAction::Focus { target } => format!("focus {target}"),
            UiaAction::Click { target } => format!("click {target}"),
            UiaAction::SetValue { target, text } => {
                format!("set_value {target} = {}", preview(text))
            }
            UiaAction::FocusByName { target } => format!("focus_by_name \"{target}\""),
            UiaAction::ClickByName { target } => format!("click_by_name \"{target}\""),
            UiaAction::SetValueByName { target, text } => {
                format!("set_value_by_name \"{target}\" = {}", preview(text))
            }
            UiaAction::Type { text } => format!("type {}", preview(text)),
            UiaAction::Key { key } => format!("key {key}"),
            UiaAction::Scroll {
                target,
                direction,
                amount,
            } => format!("scroll {target} {direction} {amount}"),
            UiaAction::ReadText { target } => format!("read_text {target}"),
            UiaAction::Wait { ms } => format!("wait {ms}ms"),
            UiaAction::Done { summary } => format!("done: {summary}"),
            UiaAction::LaunchApp { name } => format!("launch_app \"{name}\""),
        }
    }
}

/// Parse a model response into (thinking, view_id, actions[]).
/// Accepts both `actions: [...]` (preferred, batched) and `action: {...}`
/// (back-compat, single). Always returns a non-empty Vec.
fn parse_uia_response(raw: &str) -> Result<(String, String, Vec<UiaAction>)> {
    // Reasoning models (e.g. LFM2.5) prefix a <think>…</think> block. Strip it
    // before parsing so stray braces in the reasoning can't corrupt the action
    // JSON, and so "JSON only inside the think block" cleanly becomes "no JSON".
    let cleaned = strip_think_blocks(raw);
    if cleaned.len() != raw.trim().len() {
        log::debug!(
            "UIA: stripped <think> reasoning before parse ({} -> {} chars)",
            raw.trim().len(),
            cleaned.len()
        );
    }
    let r: RawResponse = agent_common::parse_response(&cleaned)?;
    let raw_list: Vec<agent_common::RawAction> = if !r.actions.is_empty() {
        r.actions
    } else if let Some(a) = r.action {
        vec![a]
    } else {
        return Err(anyhow!(
            "Response has neither 'actions': [...] nor 'action': {{...}}"
        ));
    };

    let actions: Vec<UiaAction> = raw_list
        .into_iter()
        .map(parse_single_action)
        .collect::<Result<_>>()?;
    Ok((r.thinking, r.view_id, actions))
}

fn parse_single_action(a: agent_common::RawAction) -> Result<UiaAction> {
    let action = match a.kind.as_str() {
        "focus" => UiaAction::Focus {
            target: a.target.ok_or_else(|| anyhow!("focus requires 'target'"))?,
        },
        "click" => UiaAction::Click {
            target: a.target.ok_or_else(|| anyhow!("click requires 'target'"))?,
        },
        "set_value" => UiaAction::SetValue {
            target: a
                .target
                .ok_or_else(|| anyhow!("set_value requires 'target'"))?,
            text: a.text.ok_or_else(|| anyhow!("set_value requires 'text'"))?,
        },
        "focus_by_name" => UiaAction::FocusByName {
            target: a
                .target
                .ok_or_else(|| anyhow!("focus_by_name requires 'target' (element name)"))?,
        },
        "click_by_name" => UiaAction::ClickByName {
            target: a
                .target
                .ok_or_else(|| anyhow!("click_by_name requires 'target' (element name)"))?,
        },
        "set_value_by_name" => UiaAction::SetValueByName {
            target: a
                .target
                .ok_or_else(|| anyhow!("set_value_by_name requires 'target' (element name)"))?,
            text: a
                .text
                .ok_or_else(|| anyhow!("set_value_by_name requires 'text'"))?,
        },
        "type" => UiaAction::Type {
            text: a.text.ok_or_else(|| anyhow!("type requires 'text'"))?,
        },
        "key" => UiaAction::Key {
            key: a.key.ok_or_else(|| anyhow!("key requires 'key'"))?,
        },
        "scroll" => UiaAction::Scroll {
            target: a
                .target
                .ok_or_else(|| anyhow!("scroll requires 'target'"))?,
            direction: a
                .direction
                .ok_or_else(|| anyhow!("scroll requires 'direction'"))?,
            // 500 increments covers long docs without being absurd.
            amount: a.amount.map(|n| n.max(1).min(500) as u32).unwrap_or(1),
        },
        "read_text" => UiaAction::ReadText {
            target: a
                .target
                .ok_or_else(|| anyhow!("read_text requires 'target'"))?,
        },
        "wait" => UiaAction::Wait {
            // Up to 30 s — heavy IDEs and browsers loading large pages
            // routinely need more than 5 s to render the next view.
            ms: a
                .ms
                .ok_or_else(|| anyhow!("wait requires 'ms'"))?
                .clamp(100, 30_000) as u32,
        },
        "done" => UiaAction::Done {
            summary: a
                .summary
                .ok_or_else(|| anyhow!("done requires 'summary'"))?,
        },
        "launch_app" => UiaAction::LaunchApp {
            // Reuses the `target` field — for launch_app it carries the
            // friendly app name (e.g. "calculator", "notepad").
            name: a
                .target
                .or(a.text)
                .ok_or_else(|| anyhow!("launch_app requires 'target' (app name)"))?,
        },
        other => return Err(anyhow!("Unknown action type '{other}'")),
    };
    Ok(action)
}

// ---------------------------------------------------------------------------
// Event payloads
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone)]
struct AgentStepEvent {
    /// Which inference call this belongs to (1-indexed). Multiple actions
    /// can share the same `step` when the model batched them.
    step: u32,
    /// 0-indexed position within the batch from this inference.
    action_index: u32,
    /// Total number of actions in this batch.
    action_count: u32,
    /// Model's `thinking` for the whole batch — same on every event in a batch.
    thinking: String,
    view_id: String,
    /// Only set on the FIRST action of a batch (action_index == 0) to avoid
    /// shipping the full UIA tree text once per action.
    #[serde(skip_serializing_if = "Option::is_none")]
    view_text: Option<String>,
    action: UiaAction,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    /// Populated only when the action is `read_text`.
    #[serde(skip_serializing_if = "Option::is_none")]
    read_result: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct AgentDoneEvent {
    pub summary: String,
    pub total_steps: u32,
    pub action_kinds: Vec<String>,
}

pub enum SessionOutcome {
    Done(AgentDoneEvent),
    Stopped(String),
    Error(String),
}

// ---------------------------------------------------------------------------
// Loop entry
// ---------------------------------------------------------------------------

pub fn run_session(
    task: String,
    app: AppHandle,
    kill_switch: Arc<AtomicBool>,
    background: bool,
) -> SessionOutcome {
    match run_session_inner(&task, &app, &kill_switch, background) {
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
                log::error!("UIA agent loop failed: {e:?}");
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
    background: bool,
) -> Result<AgentDoneEvent> {
    // 1. COM init on this thread (STA, idempotent). If we hit
    //    RPC_E_CHANGED_MODE here, the fix is the same fresh-thread spawn
    //    pattern used in windows-capture (Phase 1).
    uia::initialize_com().context("Failed to initialize COM for UIA on agent thread")?;

    // 2. ALWAYS run the agent on its designated model (LFM2.5), regardless of
    //    the chat-selected model. A heavy chat model (e.g. the 9B) would make
    //    the agent both slow and a weaker tool-caller. If the resident model is
    //    already the agent model we reuse it; otherwise we load the agent model,
    //    swapping out whatever chat model was resident (RAM is too tight to hold
    //    both). `agent_running` already prevents chat/agent overlap, so holding
    //    state.loaded for the whole session is safe (nothing the agent re-locks).
    let state = app.state::<commands::AppState>();
    let mut chat_guard = state
        .loaded
        .lock()
        .map_err(|e| anyhow!("loaded-model lock poisoned: {e:?}"))?;
    let agent_path = commands::agent_model_path(app);
    let resident_is_agent = matches!(
        (chat_guard.as_ref().map(|s| s.path()), agent_path.as_deref()),
        (Some(resident), Some(agent)) if resident == agent
    );
    if !resident_is_agent {
        match chat_guard.as_ref().map(|s| s.path().to_string()) {
            Some(resident) => log::info!(
                "UIA agent: resident model ({resident}) is not the agent model — loading '{}' (swapping out the chat model)",
                commands::AGENT_MODEL_ID
            ),
            None => log::info!(
                "UIA agent: no resident model — loading agent model '{}'",
                commands::AGENT_MODEL_ID
            ),
        }
        // Drop the old chat model before loading, to free its RAM first.
        *chat_guard = None;
        *chat_guard = Some(
            commands::load_agent_model(app)
                .context("Failed to load the model for the computer-use agent")?,
        );
    }
    let loaded_ref = chat_guard.as_ref().expect("agent model populated above");
    let model_path = loaded_ref.path().to_string();
    let backend = loaded_ref.backend();
    let model = loaded_ref.model();
    log::info!("Computer-use (UIA) session using agent model (path {})", crate::commands::path_for_log(std::path::Path::new(&model_path)));

    // 4. Per-step context strategy depends on the model architecture.
    //    Transformer: ONE persistent context, system prefilled once and KV
    //    reused across steps (plus the on-disk system-block KV cache).
    //    Recurrent/hybrid (LFM2.5, mamba, …): the memory state can't be
    //    appended/reused across steps (→ NoKvCacheSlot), so we keep NO
    //    persistent context and re-decode the full transcript into a fresh
    //    context each step (prefill is cheap on these models).
    const N_CTX: u32 = 8_192;
    const N_BATCH: u32 = 2_048;
    let make_ctx_params = || {
        crate::inference::f16_cache_attention(
            LlamaContextParams::default().with_n_ctx(NonZeroU32::new(N_CTX)).with_n_batch(N_BATCH),
        )
    };

    let mut system_prompt = if background {
        SYSTEM_PROMPT_BACKGROUND.to_string()
    } else {
        SYSTEM_PROMPT.to_string()
    };
    system_prompt.push_str(crate::policy::COMPUTER_USE_POLICY);
    log::info!(
        "Computer-use (UIA) session mode: {}",
        if background {
            "background"
        } else {
            "foreground"
        }
    );
    let system_text = build_system_chatml(&system_prompt);

    // Architecture detected from the LOADED model (llama.cpp), not the filename.
    // A model needs the recurrent re-decode path if it has ANY recurrent/SSM
    // layers — true for pure recurrent (Mamba/RWKV) AND hybrids (LFM2.5, Qwen3.5,
    // Jamba, Granite…), whose recurrent state can't survive cross-step KV append.
    // The old filename heuristic is kept only as a cross-check in the log, since
    // it silently mislabels hybrids like Qwen3.5 (no "mamba" in the name).
    let arch_recurrent = model.is_recurrent();
    let arch_hybrid = model.is_hybrid();
    let is_recurrent = arch_recurrent || arch_hybrid;
    let filename_guess = model_is_recurrent(&model_path);
    log::info!(
        "Agent model routing: is_recurrent={arch_recurrent} is_hybrid={arch_hybrid} -> {} \
         (filename heuristic would have said: {})",
        if is_recurrent {
            "RECURRENT path (full re-decode each step, no cross-step KV reuse)"
        } else {
            "TRANSFORMER path (cross-step KV reuse)"
        },
        if filename_guess {
            "recurrent"
        } else {
            "transformer"
        }
    );

    // Transformer path populates `persistent_ctx` + `n_past`; recurrent path
    // uses `transcript` (the running ChatML conversation) + a fresh ctx/step.
    let mut persistent_ctx: Option<llama_cpp_2::context::LlamaContext> = None;
    let mut n_past: i32 = 0;
    let mut transcript = String::new();

    if is_recurrent {
        log::info!(
            "UIA agent: recurrent model — re-decoding the full transcript each step \
             (no cross-step KV reuse, no disk KV cache)"
        );
        transcript = system_text;
    } else {
        let mut ctx = model
            .new_context(backend, make_ctx_params())
            .context("Failed to create agent context")?;
        let model_size = std::fs::metadata(&model_path).map(|m| m.len()).unwrap_or(0);
        let cache_key = agent_kv_cache::key_for(&system_prompt, &model_path, model_size);
        let cache_path = agent_kv_cache::cache_file_path(app, &cache_key)
            .context("Failed to resolve KV cache path")?;
        let system_tokens = model
            .str_to_token(&system_text, AddBos::Always)
            .context("Failed to tokenize system block")?;
        n_past = match agent_kv_cache::try_load(&mut ctx, &cache_path, system_tokens.len()) {
            agent_kv_cache::LoadOutcome::Hit { token_count } => {
                log::info!("UIA KV cache HIT — system block restored ({token_count} tokens)");
                token_count as i32
            }
            agent_kv_cache::LoadOutcome::Miss { reason } => {
                log::info!("UIA KV cache MISS ({reason}) — prefilling system block");
                let mut npa: i32 = 0;
                prefill_into_context(&mut ctx, &system_tokens, &mut npa, N_BATCH)
                    .context("System-block prefill failed")?;
                if let Err(e) = agent_kv_cache::save(&ctx, &cache_path, &system_tokens) {
                    log::warn!("UIA KV cache save failed (continuing): {e:#}");
                }
                npa
            }
        };
        persistent_ctx = Some(ctx);
    }

    let mut action_kinds: Vec<String> = Vec::new();
    let mut final_summary: Option<String> = None;
    let mut consecutive_soft_failures: u32 = 0;
    let mut last_error: Option<String> = None;
    // §3 lock: only the MOST RECENT read_text annotation persists. Each new
    // read_text overwrites this; old reads do not accumulate.
    let mut last_read: Option<(String, String)> = None;
    let mut total_steps: u32 = 0;
    // Background mode only: the PID of the app the agent launched and is
    // currently driving. None until the first launch_app. The per-step
    // view is captured from this process's windows, and background by-name
    // actions resolve against it.
    let mut tracked_pid: Option<u32> = None;
    // Stuck-loop guard state (see the end of the step body).
    let mut last_action_sig: Option<String> = None;
    let mut identical_action_runs: u32 = 0;

    for step in 1..=MAX_STEPS {
        if kill_switch.load(Ordering::SeqCst) {
            return Err(anyhow!("User pressed STOP at step {step}"));
        }

        // 5. Capture view. Foreground mode walks the foreground window.
        //    Background mode walks the windows of the app the agent
        //    launched (tracked_pid); before the first launch_app there is
        //    no app yet, so we hand the model a synthetic view that tells
        //    it to launch one.
        let view_started = std::time::Instant::now();
        let snap = if background {
            match tracked_pid {
                Some(pid) => uia::view_process(pid).with_context(|| {
                    format!("Step {step}: background view capture failed (pid {pid})")
                })?,
                None => uia::ViewSnapshot {
                    text: "No application is open yet. Your first action must be \
                           launch_app, e.g. {\"type\":\"launch_app\",\"target\":\"calculator\"}.\n"
                        .to_string(),
                    elements: HashMap::new(),
                    truncated: false,
                },
            }
        } else {
            uia::view_active_window()
                .with_context(|| format!("Step {step}: view capture failed"))?
        };
        let view_ms = view_started.elapsed().as_millis();
        let view_id = format!("v{step}");

        // 6. Build the per-step user block (only the changing parts — the
        //    task lives in step 1's block; history lives in the KV cache).
        let task_in_block = if step == 1 { Some(task) } else { None };
        let user_block = build_user_block(
            task_in_block,
            &view_id,
            &snap.text,
            last_read.as_ref(),
            last_error.as_deref(),
        );
        last_error = None;

        // 7-9. Prepare this step's context and sample the response.
        //      Transformer: append the new turn into the persistent KV cache
        //      (cheap — only the new tokens are decoded). Recurrent: re-decode
        //      the full transcript + this turn into a FRESH context (its memory
        //      state can't be reused across steps), and remember the turn.
        // Prefill cost (context setup + decoding the prompt) is timed separately
        // from generation so the per-step line can attribute the two. `gen_ms`
        // below = stream wall time minus the action-execution time inside it.
        let prefill_ms: u128;
        let prefill_tokens: usize;
        let gen_started;
        let stream_outcome = if is_recurrent {
            let step_user =
                format!("<|im_start|>user\n{user_block}<|im_end|>\n<|im_start|>assistant\n");
            let step_prompt = format!("{transcript}{step_user}");
            let tokens = model
                .str_to_token(&step_prompt, AddBos::Always)
                .with_context(|| format!("Step {step}: tokenize failed"))?;
            if tokens.len() + 96 >= N_CTX as usize {
                return Err(anyhow!(
                    "Step {step}: the conversation grew past the {N_CTX}-token window \
                     ({} tokens). History summarisation comes in Stage 2.",
                    tokens.len()
                ));
            }
            prefill_tokens = tokens.len();
            log::info!(
                "UIA agent step {step} cache: RECURRENT re-decode — 0 reused, \
                 {} tokens decoded (full transcript, fresh context)",
                tokens.len()
            );
            let prefill_started = std::time::Instant::now();
            let mut step_ctx = model
                .new_context(backend, make_ctx_params())
                .with_context(|| format!("Step {step}: failed to create context"))?;
            let mut np: i32 = 0;
            prefill_into_context(&mut step_ctx, &tokens, &mut np, N_BATCH)
                .with_context(|| format!("Step {step}: prefill failed"))?;
            prefill_ms = prefill_started.elapsed().as_millis();
            gen_started = std::time::Instant::now();
            let outcome = stream_sample_and_dispatch(
                &model,
                &mut step_ctx,
                &mut np,
                step,
                &view_id,
                &snap,
                &mut last_read,
                &mut action_kinds,
                app,
                background,
                &mut tracked_pid,
            )?;
            // Keep the (reasoning-stripped) assistant turn so the next step
            // sees what it already did — this is what stops action loops.
            let assistant = strip_think_blocks(&outcome.raw);
            transcript = format!("{step_prompt}{assistant}<|im_end|>\n");
            outcome
        } else {
            let ctx = persistent_ctx
                .as_mut()
                .expect("transformer context present");
            let append_text = if step == 1 {
                build_first_user_chatml(&user_block)
            } else {
                build_next_turn_chatml(&user_block)
            };
            let tokens = model
                .str_to_token(&append_text, AddBos::Never)
                .with_context(|| format!("Step {step}: tokenize failed"))?;
            if (n_past as usize) + tokens.len() >= N_CTX as usize {
                return Err(anyhow!(
                    "Context window exhausted at step {step}: {} + {} >= {}",
                    n_past,
                    tokens.len(),
                    N_CTX
                ));
            }
            prefill_tokens = tokens.len();
            // n_past is everything already resident in the KV cache (system block
            // + all prior turns) — that's what gets REUSED; only the new turn's
            // tokens are decoded this step.
            log::info!(
                "UIA agent step {step} cache: TRANSFORMER KV reuse — {} reused, \
                 {} new tokens decoded",
                n_past,
                tokens.len()
            );
            let prefill_started = std::time::Instant::now();
            prefill_into_context(ctx, &tokens, &mut n_past, N_BATCH)
                .with_context(|| format!("Step {step}: prefill failed"))?;
            prefill_ms = prefill_started.elapsed().as_millis();
            gen_started = std::time::Instant::now();
            stream_sample_and_dispatch(
                &model,
                ctx,
                &mut n_past,
                step,
                &view_id,
                &snap,
                &mut last_read,
                &mut action_kinds,
                app,
                background,
                &mut tracked_pid,
            )?
        };

        // Per-phase timing for this step. gen_ms isolates pure token generation
        // by subtracting the action-execution time that runs interleaved inside
        // the stream loop. total = view capture + prefill + stream wall.
        let stream_wall = gen_started.elapsed().as_millis();
        let action_ms = stream_outcome.action_exec_ms;
        let gen_ms = stream_wall.saturating_sub(action_ms);
        let gen_tokens = stream_outcome.gen_tokens;
        let total_ms = view_ms + prefill_ms + stream_wall;
        let tok_s = if gen_ms > 0 {
            gen_tokens as f64 * 1000.0 / gen_ms as f64
        } else {
            0.0
        };
        log::info!(
            "UIA agent step {step} timing: view {view_ms}ms | prefill {prefill_ms}ms \
             ({prefill_tokens} tok) | gen {gen_ms}ms ({gen_tokens} tok, {tok_s:.1} tok/s) | \
             actions {action_ms}ms | total {total_ms}ms"
        );
        log::info!("UIA agent step {step} raw response: {}", stream_outcome.raw);
        total_steps += 1;

        // Stuck-loop guard: if the model emits the same action (ignoring the
        // per-step view id) several steps running, abort instead of burning
        // steps relaunching the same app.
        let action_sig = normalize_action_signature(&strip_think_blocks(&stream_outcome.raw));
        if !action_sig.is_empty() && Some(&action_sig) == last_action_sig.as_ref() {
            identical_action_runs += 1;
            if identical_action_runs >= MAX_IDENTICAL_ACTIONS {
                return Err(anyhow!(
                    "Agent repeated the same action {MAX_IDENTICAL_ACTIONS} steps in a row \
                     without progress — stopping. Last: {action_sig}"
                ));
            }
        } else {
            identical_action_runs = 1;
            last_action_sig = Some(action_sig);
        }

        match stream_outcome.result {
            StreamResult::Done(summary) => {
                final_summary = Some(summary);
                break;
            }
            StreamResult::ParseError(parse_err) => {
                consecutive_soft_failures += 1;
                if consecutive_soft_failures >= MAX_CONSECUTIVE_SOFT_FAILURES {
                    return Err(anyhow!(
                        "Model produced unparseable output {MAX_CONSECUTIVE_SOFT_FAILURES} steps in a row. Last error: {parse_err}"
                    ));
                }
                last_error = Some(format!(
                    "Your previous reply had no usable action JSON ({parse_err}). Respond with \
                     ONLY the JSON object (\"actions\": [...]) — no reasoning, no <think> block, \
                     no prose."
                ));
            }
            StreamResult::ActionError {
                action_index,
                action_kind,
                err,
                action_desc,
            } => {
                consecutive_soft_failures += 1;
                if consecutive_soft_failures >= MAX_CONSECUTIVE_SOFT_FAILURES {
                    return Err(anyhow!(
                        "Action execution failed {MAX_CONSECUTIVE_SOFT_FAILURES} steps in a row. Last error: {err}"
                    ));
                }
                // Compact, structured failure line. `err` already carries the
                // remedy (e.g. "try 'type' or 'focus' + 'type'"); we prepend the
                // exact action that failed so the model sees verb+element+value.
                let action_part = action_desc.unwrap_or_else(|| action_kind.clone());
                last_error = Some(format!(
                    "action #{} `{action_part}` failed: {err}",
                    action_index + 1
                ));
            }
            StreamResult::CompletedBatch => {
                consecutive_soft_failures = 0;
            }
        }
    }

    let summary = final_summary.unwrap_or_else(|| {
        format!("Loop ended without an explicit done action (hit the {MAX_STEPS}-step cap).")
    });

    Ok(AgentDoneEvent {
        summary,
        total_steps,
        action_kinds,
    })
}

// ---------------------------------------------------------------------------
// Prompt assembly — conversational ChatML for KV cache reuse
// ---------------------------------------------------------------------------

/// The system block on its own. Prefilled at session start (or restored
/// from the disk KV cache). Doesn't include any user content.
fn build_system_chatml(system_prompt: &str) -> String {
    format!("<|im_start|>system\n{system_prompt}<|im_end|>\n")
}

/// Step 1 append-text: just the first user turn + assistant prefix.
/// The system block is already in the KV cache (either prefilled at
/// session start or loaded from disk), so we don't re-include it here.
fn build_first_user_chatml(user_block: &str) -> String {
    format!(
        "<|im_start|>user\n{user_block}<|im_end|>\n\
         <|im_start|>assistant\n"
    )
}

/// Step N+1 append-text: close the prior assistant turn (its content is
/// already in the KV cache from sample_action — we MUST NOT re-include it
/// or we double-prefill at new positions), open new user turn, then open
/// assistant for the next response.
///
/// The model never emitted <|im_end|> itself (we stopped sampling at the
/// JSON's closing brace), so we inject it here at the turn boundary.
fn build_next_turn_chatml(user_block: &str) -> String {
    format!(
        "<|im_end|>\n\
         <|im_start|>user\n{user_block}<|im_end|>\n\
         <|im_start|>assistant\n"
    )
}

/// Per-step user block. Task is only injected on step 1 (later steps have
/// it in the KV cache via the original user turn). Prior actions live in
/// the KV cache as past assistant turns — we don't re-state them.
fn build_user_block(
    task_if_first: Option<&str>,
    view_id: &str,
    view_text: &str,
    last_read: Option<&(String, String)>,
    last_error: Option<&str>,
) -> String {
    let mut out = String::new();

    // The most-recent failure goes FIRST and loud — it must not get lost behind
    // prior turns in the running transcript. This is the only error that matters
    // (earlier ones are resolved or stale); act on THIS one.
    if let Some(err) = last_error {
        out.push_str(&format!(
            ">>> LAST ACTION FAILED — fix this before anything else <<<\n\
             {err}\n\
             Pick a DIFFERENT action that the target element's can=[...] list \
             actually supports. Do not repeat the failed action.\n\n"
        ));
    }

    if let Some((target, text)) = last_read {
        out.push_str(&format!("Last read of {target}: {text}\n\n"));
    }

    if let Some(task) = task_if_first {
        out.push_str(&format!("Task: {task}\n\n"));
    }

    out.push_str(&format!("Current view (id={view_id}):\n{view_text}\n"));
    out.push_str(&format!(
        "Respond with one JSON object containing \"actions\": [...] as specified. \
         Echo view_id=\"{view_id}\"."
    ));

    out
}

/// True for hybrid/recurrent model families whose memory state can't be
/// reused across agent steps the way a transformer's KV cache can (appending
/// + restoring fails with NoKvCacheSlot). These need a fresh full re-decode
/// each step. Detected from the model file; extend as families are added.
/// (No GGUF-metadata accessor is exposed by our llama wrapper yet, so we key
/// off the filename, which is reliable for the catalog models.)
fn model_is_recurrent(model_path: &str) -> bool {
    let lower = crate::text_safe::lower(&model_path);
    [
        "lfm2",
        "mamba",
        "rwkv",
        "jamba",
        "falcon-mamba",
        "falcon3-mamba",
        "plamo-2",
        "plamo2",
        "recurrentgemma",
    ]
    .iter()
    .any(|family| lower.contains(family))
}

/// Remove `<think>…</think>` reasoning blocks from a model response before we
/// parse it for action JSON. Handles multiple blocks and an UNCLOSED `<think>`
/// (the model never finished reasoning) by dropping from the open tag to the
/// end. Returns the trimmed remainder — which may be empty (no action emitted)
/// or, if the model put its JSON inside the think block, also empty, both of
/// which the caller treats as "no parseable action → retry".
fn strip_think_blocks(raw: &str) -> String {
    let mut s = raw.to_string();
    loop {
        let Some(start) = s.find("<think>") else {
            break;
        };
        match s[start..].find("</think>") {
            Some(rel_end) => {
                let end = start + rel_end + "</think>".len();
                s.replace_range(start..end, "");
            }
            None => {
                s.truncate(start);
                break;
            }
        }
    }
    s.trim().to_string()
}

/// Collapse the volatile per-step view id (`v1`, `v2`, …) and whitespace so the
/// SAME action taken on different steps yields the same signature — used by the
/// stuck-loop guard so it triggers on a repeated action despite the changing id.
fn normalize_action_signature(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == 'v' && chars.peek().is_some_and(|n| n.is_ascii_digit()) {
            while chars.peek().is_some_and(|n| n.is_ascii_digit()) {
                chars.next();
            }
            out.push_str("v#");
        } else if c.is_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

// ---------------------------------------------------------------------------
// Inference — prefill helper + greedy sampler with brace-balanced stop
// ---------------------------------------------------------------------------

/// Tokenize-and-prefill a slice of new text into an existing context.
/// `n_past` is advanced by the number of tokens fed.
fn prefill_into_context(
    ctx: &mut llama_cpp_2::context::LlamaContext,
    tokens: &[llama_cpp_2::token::LlamaToken],
    n_past: &mut i32,
    n_batch: u32,
) -> Result<()> {
    let n_tokens = tokens.len();
    if n_tokens == 0 {
        return Ok(());
    }
    let chunk = n_batch as usize;
    let mut pos = 0;
    while pos < n_tokens {
        let end = (pos + chunk).min(n_tokens);
        let mut batch = LlamaBatch::new(end - pos, 1);
        for (i, &token) in tokens[pos..end].iter().enumerate() {
            let absolute_pos = *n_past + (pos + i) as i32;
            let is_last_overall = (pos + i) == n_tokens - 1;
            batch
                .add(token, absolute_pos, &[0], is_last_overall)
                .context("Failed to add token to prefill batch")?;
        }
        ctx.decode(&mut batch)
            .context("Failed to run prefill batch")?;
        pos = end;
    }
    *n_past += n_tokens as i32;
    Ok(())
}

/// What happened during a streaming sample round.
struct StreamOutcome {
    /// Full raw model output for logging.
    raw: String,
    /// Why we exited the streaming loop.
    result: StreamResult,
    /// Number of tokens sampled (generation). For the per-step timing line.
    gen_tokens: u32,
    /// Wall time spent inside execute_one_action this step, in ms. Subtracted
    /// from the stream wall time to isolate pure generation cost.
    action_exec_ms: u128,
}

enum StreamResult {
    /// Response completed cleanly. action_kinds got populated as we went.
    CompletedBatch,
    /// Model emitted a `done` action — break out of the outer step loop
    /// with this summary.
    Done(String),
    /// One of the actions in the batch failed to parse or execute. The
    /// outer loop turns this into a soft failure + retry.
    ActionError {
        action_index: u32,
        action_kind: String,
        err: String,
        /// Human-readable "verb target = value" of the action that failed, when
        /// the action parsed (None for pre-parse failures). Feeds the prominent
        /// failure line in the next step's prompt.
        action_desc: Option<String>,
    },
    /// JSON parse failed at the response level (no actions could be
    /// streamed AND the fallback whole-response parse also rejected).
    ParseError(String),
}

/// Sample tokens, incrementally parse the JSON response, and dispatch
/// each action object the moment its closing `}` arrives in the buffer.
/// Designed for the `actions: [{...}, {...}, ...]` shape; falls back to
/// the back-compat `action: {...}` shape via parse_uia_response if the
/// streaming dispatch sees no action objects by the time the response
/// closes.
#[allow(clippy::too_many_arguments)]
fn stream_sample_and_dispatch(
    model: &llama_cpp_2::model::LlamaModel,
    ctx: &mut llama_cpp_2::context::LlamaContext,
    n_past: &mut i32,
    step: u32,
    view_id: &str,
    snap: &uia::ViewSnapshot,
    last_read: &mut Option<(String, String)>,
    action_kinds: &mut Vec<String>,
    app: &AppHandle,
    background: bool,
    tracked_pid: &mut Option<u32>,
) -> Result<StreamOutcome> {
    let mut sampler = crate::inference::greedy_sampler(model);
    let mut decoder = encoding_rs::UTF_8.new_decoder();
    let mut output = String::new();
    let mut feed_batch = LlamaBatch::new(1, 1);

    // JSON state machine as we walk new bytes:
    //   depth tracks `{` `[` opens minus `}` `]` closes
    //   in_string + escape mask out braces inside quoted strings
    //   entered_actions_array becomes true when we see the `[` opening
    //     the top-level actions array (the first `[` at depth==2 after
    //     the response `{` opened at depth==1)
    //   action_start records the byte offset of the most recent `{` we
    //     entered inside that array — so when its matching `}` brings
    //     depth back to 2, we can slice [action_start ..= here] as one
    //     complete action JSON object.
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escape = false;
    let mut entered_actions_array = false;
    let mut action_start: Option<usize> = None;
    let mut action_index: u32 = 0;
    let mut emitted_view_text = false;

    let mut early_exit: Option<StreamResult> = None;
    // Per-step metrics (see the summary line in the outer loop).
    let mut gen_tokens: u32 = 0;
    let mut action_exec_ms: u128 = 0;

    for _ in 0..MAX_ACTION_TOKENS {
        let next_token = sampler.sample(ctx, -1);

        if model.is_eog_token(next_token) {
            break;
        }
        gen_tokens += 1;

        let piece = model
            .token_to_piece(next_token, &mut decoder, true, None)
            .context("Failed to decode action token")?;
        let piece_start = output.len();
        output.push_str(&piece);

        // Walk the new bytes and update JSON state. Track action
        // boundaries; when one closes, dispatch + emit.
        let mut should_stop = false;
        for (off, b) in piece.bytes().enumerate() {
            let global = piece_start + off;
            if in_string {
                if escape {
                    escape = false;
                } else if b == b'\\' {
                    escape = true;
                } else if b == b'"' {
                    in_string = false;
                }
                continue;
            }
            match b {
                b'"' => in_string = true,
                b'{' => {
                    if entered_actions_array && depth == 2 {
                        action_start = Some(global);
                    }
                    depth += 1;
                }
                b'[' => {
                    depth += 1;
                    if depth == 2 && !entered_actions_array {
                        entered_actions_array = true;
                    }
                }
                b']' => {
                    depth -= 1;
                }
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        // Top-level response object closed — done sampling.
                        should_stop = true;
                    } else if depth == 2 && entered_actions_array {
                        // One action just closed. Slice, parse, dispatch.
                        let start = match action_start.take() {
                            Some(s) => s,
                            None => {
                                early_exit = Some(StreamResult::ParseError(
                                    "action close without matching open".to_string(),
                                ));
                                should_stop = true;
                                break;
                            }
                        };
                        let action_text = output[start..=global].to_string();

                        // Parse single action
                        let raw_action: agent_common::RawAction =
                            match serde_json::from_str(&action_text) {
                                Ok(a) => a,
                                Err(e) => {
                                    early_exit = Some(StreamResult::ActionError {
                                        action_index,
                                        action_kind: "?".to_string(),
                                        err: format!("parse: {e}"),
                                        action_desc: None,
                                    });
                                    should_stop = true;
                                    break;
                                }
                            };
                        let action = match parse_single_action(raw_action) {
                            Ok(a) => a,
                            Err(e) => {
                                early_exit = Some(StreamResult::ActionError {
                                    action_index,
                                    action_kind: "?".to_string(),
                                    err: e.to_string(),
                                    action_desc: None,
                                });
                                should_stop = true;
                                break;
                            }
                        };

                        // Execute and emit
                        let mut read_result: Option<String> = None;
                        let exec_started = std::time::Instant::now();
                        let exec_result = execute_one_action(
                            &action,
                            snap,
                            last_read,
                            &mut read_result,
                            background,
                            tracked_pid,
                        );
                        action_exec_ms += exec_started.elapsed().as_millis();

                        let view_text_for_event = if !emitted_view_text {
                            emitted_view_text = true;
                            Some(snap.text.clone())
                        } else {
                            None
                        };

                        let _ = app.emit(
                            EVENT_STEP,
                            AgentStepEvent {
                                step,
                                action_index,
                                // 0 = "streaming — total unknown until response
                                // closes." Frontend handles this by dropping the
                                // "of T" suffix from the Step label.
                                action_count: 0,
                                thinking: String::new(),
                                view_id: view_id.to_string(),
                                view_text: view_text_for_event,
                                action: action.clone(),
                                ok: exec_result.is_ok(),
                                error: exec_result.as_ref().err().map(|e| format!("{e:#}")),
                                read_result,
                            },
                        );

                        let action_kind = action.kind_name().to_string();
                        match exec_result {
                            Ok(_) => {
                                action_kinds.push(action_kind.clone());
                                if let UiaAction::Done { summary } = &action {
                                    early_exit = Some(StreamResult::Done(summary.clone()));
                                    should_stop = true;
                                    break;
                                }
                                if let UiaAction::LaunchApp { .. } = &action {
                                    // launch_app switched tracked_pid and the
                                    // current view is now stale. End the batch
                                    // so the next step captures the new app's
                                    // view before any further action runs.
                                    early_exit = Some(StreamResult::CompletedBatch);
                                    should_stop = true;
                                    break;
                                }
                                action_index += 1;
                            }
                            Err(e) => {
                                early_exit = Some(StreamResult::ActionError {
                                    action_index,
                                    action_kind,
                                    err: format!("{e:#}"),
                                    action_desc: Some(action.summarize()),
                                });
                                should_stop = true;
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if should_stop {
            break;
        }

        feed_batch.clear();
        feed_batch
            .add(next_token, *n_past, &[0], true)
            .context("Failed to add sampled token")?;
        *n_past += 1;
        ctx.decode(&mut feed_batch)
            .context("Failed to decode sampled token")?;
    }

    // If we exited via early_exit (done / error), return it. Otherwise
    // determine the outcome from what we observed.
    if let Some(result) = early_exit {
        return Ok(StreamOutcome {
            raw: output,
            result,
            gen_tokens,
            action_exec_ms,
        });
    }

    // Streamed nothing? That means either:
    //   - the model returned the back-compat `action: {...}` single-shape
    //   - the model emitted invalid JSON the streaming parser couldn't follow
    // Fall back to the full-response parse_uia_response and dispatch
    // serially. Handles both cases.
    if action_index == 0 && !entered_actions_array {
        match parse_uia_response(&output) {
            Ok((_thinking, _vid, batch)) => {
                let batch_count = batch.len() as u32;
                for (i, action) in batch.iter().enumerate() {
                    let mut read_result: Option<String> = None;
                    let exec_started = std::time::Instant::now();
                    let exec_result = execute_one_action(
                        action,
                        snap,
                        last_read,
                        &mut read_result,
                        background,
                        tracked_pid,
                    );
                    action_exec_ms += exec_started.elapsed().as_millis();
                    let _ = app.emit(
                        EVENT_STEP,
                        AgentStepEvent {
                            step,
                            action_index: i as u32,
                            action_count: batch_count,
                            thinking: String::new(),
                            view_id: view_id.to_string(),
                            view_text: if i == 0 {
                                Some(snap.text.clone())
                            } else {
                                None
                            },
                            action: action.clone(),
                            ok: exec_result.is_ok(),
                            error: exec_result.as_ref().err().map(|e| format!("{e:#}")),
                            read_result,
                        },
                    );
                    let action_kind = action.kind_name().to_string();
                    match exec_result {
                        Ok(_) => {
                            action_kinds.push(action_kind.clone());
                            if let UiaAction::Done { summary } = action {
                                return Ok(StreamOutcome {
                                    raw: output,
                                    result: StreamResult::Done(summary.clone()),
                                    gen_tokens,
                                    action_exec_ms,
                                });
                            }
                            if let UiaAction::LaunchApp { .. } = action {
                                // View is now stale — end the batch so the
                                // next step sees the launched app's tree.
                                return Ok(StreamOutcome {
                                    raw: output,
                                    result: StreamResult::CompletedBatch,
                                    gen_tokens,
                                    action_exec_ms,
                                });
                            }
                        }
                        Err(e) => {
                            return Ok(StreamOutcome {
                                raw: output,
                                result: StreamResult::ActionError {
                                    action_index: i as u32,
                                    action_kind,
                                    err: format!("{e:#}"),
                                    action_desc: Some(action.summarize()),
                                },
                                gen_tokens,
                                action_exec_ms,
                            });
                        }
                    }
                }
                return Ok(StreamOutcome {
                    raw: output,
                    result: StreamResult::CompletedBatch,
                    gen_tokens,
                    action_exec_ms,
                });
            }
            Err(parse_err) => {
                return Ok(StreamOutcome {
                    raw: output,
                    result: StreamResult::ParseError(parse_err.to_string()),
                    gen_tokens,
                    action_exec_ms,
                });
            }
        }
    }

    Ok(StreamOutcome {
        raw: output,
        result: StreamResult::CompletedBatch,
        gen_tokens,
        action_exec_ms,
    })
}

/// Execute one resolved action. Shared between the streaming dispatcher
/// (one action per loop iteration) and the back-compat fallback (whole
/// batch parse, then iterate).
fn execute_one_action(
    action: &UiaAction,
    snap: &uia::ViewSnapshot,
    last_read: &mut Option<(String, String)>,
    read_result_out: &mut Option<String>,
    background: bool,
    tracked_pid: &mut Option<u32>,
) -> Result<()> {
    match action {
        UiaAction::Focus { target } => {
            let elem = resolve_target(target, snap, background, tracked_pid)?;
            uia::focus_element(&elem)
        }
        UiaAction::Click { target } => {
            let elem = resolve_target(target, snap, background, tracked_pid)?;
            let label = uia::element_security_label(&elem)?;
            crate::policy::validate_computer_use_target(&label).map_err(anyhow::Error::msg)?;
            uia::click_element(&elem)
        }
        UiaAction::SetValue { target, text } => {
            let elem = resolve_target(target, snap, background, tracked_pid)?;
            let label = uia::element_security_label(&elem)?;
            crate::policy::validate_computer_use_target(&label).map_err(anyhow::Error::msg)?;
            uia::set_value_element(&elem, text)
        }
        // By-name actions: background mode resolves against the launched
        // app's windows (it's off-screen, never foreground); foreground mode
        // resolves against the foreground window.
        UiaAction::FocusByName { target } => {
            if background {
                let pid = require_tracked_pid(tracked_pid)?;
                uia::focus_by_name_in_pid(pid, target)
            } else {
                uia::focus_by_name(target)
            }
        }
        UiaAction::ClickByName { target } => {
            crate::policy::validate_computer_use_target(target).map_err(anyhow::Error::msg)?;
            if background {
                let pid = require_tracked_pid(tracked_pid)?;
                uia::click_by_name_in_pid(pid, target)
            } else {
                uia::click_by_name(target)
            }
        }
        UiaAction::SetValueByName { target, text } => {
            crate::policy::validate_computer_use_target(target).map_err(anyhow::Error::msg)?;
            if background {
                let pid = require_tracked_pid(tracked_pid)?;
                uia::set_value_by_name_in_pid(pid, target, text)
            } else {
                uia::set_value_by_name(target, text)
            }
        }
        // Synthetic input lands on the OS foreground window. In background
        // mode the target app is off-screen, so we briefly focus it first —
        // invisible to the user since the window is off-screen anyway.
        UiaAction::Type { text } => {
            if background {
                let pid = require_tracked_pid(tracked_pid)?;
                focus_tracked_window(pid)?;
            }
            crate::input::type_text(text)
        }
        UiaAction::Key { key } => {
            if matches!(
                key.trim().to_ascii_lowercase().as_str(),
                "ctrl+enter" | "alt+s"
            ) {
                return Err(anyhow!(
                    "GreenCube blocked a send shortcut. Use a dedicated preview-and-confirmation flow or complete the final step yourself."
                ));
            }
            if background {
                let pid = require_tracked_pid(tracked_pid)?;
                focus_tracked_window(pid)?;
            }
            crate::input::press_key(key)
        }
        UiaAction::Scroll {
            target,
            direction,
            amount,
        } => {
            let elem = resolve_target(target, snap, background, tracked_pid)?;
            uia::scroll_element(&elem, direction, *amount)
        }
        UiaAction::ReadText { target } => {
            let elem = resolve_target(target, snap, background, tracked_pid)?;
            let text = uia::read_text_element(&elem)?;
            *read_result_out = Some(text.clone());
            *last_read = Some((target.clone(), text));
            Ok(())
        }
        UiaAction::Wait { ms } => {
            std::thread::sleep(Duration::from_millis(*ms as u64));
            Ok(())
        }
        UiaAction::LaunchApp { name } => {
            if !background {
                return Err(anyhow!("launch_app is only available in background mode"));
            }
            let launched = app_launch::launch_offscreen(name)?;
            *tracked_pid = Some(launched.pid);
            log::info!(
                "Background launch: '{name}' → pid {} (window opened off-screen)",
                launched.pid
            );
            Ok(())
        }
        UiaAction::Done { .. } => {
            // Surface the result: bring the off-screen app back on-screen so
            // the user can see what the agent did.
            if background {
                if let Some(pid) = *tracked_pid {
                    if let Some(hwnd) = uia::main_window_for_pid(pid) {
                        uia::restore_window_onscreen(hwnd);
                    }
                }
            }
            Ok(())
        }
    }
}

/// Resolve a by-id action target to a live element. The model frequently
/// passes an element *Name* where an id was expected (e.g. "Untitled"
/// instead of "W7a3f"); when the id misses the snapshot we retry it as an
/// exact Name match before giving up.
fn resolve_target(
    target: &str,
    snap: &uia::ViewSnapshot,
    background: bool,
    tracked_pid: &Option<u32>,
) -> Result<IUIAutomationElement> {
    if let Some(elem) = snap.elements.get(target) {
        return Ok(elem.clone());
    }
    let by_name = if background {
        match tracked_pid {
            Some(pid) => uia::find_by_name_in_pid(*pid, target),
            None => Err(anyhow!("no app open")),
        }
    } else {
        uia::find_by_name(target)
    };
    by_name.map_err(|_| {
        anyhow!(
            "'{target}' is neither an element id from the current view nor the \
             Name of any element. Element ids look like \"E2bc1\" and appear at \
             the START of each view line. Re-read the view and use an exact id."
        )
    })
}

/// Bring the tracked background app to keyboard focus so synthetic input
/// (type/key) lands on it. The window is off-screen, so this is invisible.
fn focus_tracked_window(pid: u32) -> Result<()> {
    let hwnd = uia::main_window_for_pid(pid)
        .ok_or_else(|| anyhow!("the launched app has no window — it may have closed"))?;
    uia::focus_window(hwnd);
    // Let the focus change settle before the keystrokes are sent.
    std::thread::sleep(Duration::from_millis(120));
    Ok(())
}

/// Background by-name actions need an app to target. Returns the tracked
/// PID, or a soft error telling the model to launch_app first.
fn require_tracked_pid(tracked_pid: &Option<u32>) -> Result<u32> {
    tracked_pid
        .ok_or_else(|| anyhow!("No app is open yet — use launch_app before targeting elements"))
}

/// Legacy non-streaming sampler. Used by `sample_action`'s remaining
/// callers (none in agent_uia after this commit — keeping the function
/// in case other code paths want it). Stops on EOG, MAX_ACTION_TOKENS,
/// or balanced top-level brace.
#[allow(dead_code)]
fn sample_action(
    model: &llama_cpp_2::model::LlamaModel,
    ctx: &mut llama_cpp_2::context::LlamaContext,
    n_past: &mut i32,
) -> Result<String> {
    let mut sampler = LlamaSampler::greedy();
    let mut decoder = encoding_rs::UTF_8.new_decoder();
    let mut output = String::new();
    let mut batch = LlamaBatch::new(1, 1);

    let mut depth: i32 = 0;
    let mut seen_open = false;
    let mut in_string = false;
    let mut escape = false;

    for _ in 0..MAX_ACTION_TOKENS {
        let next_token = sampler.sample(ctx, -1);

        if model.is_eog_token(next_token) {
            break;
        }

        let piece = model
            .token_to_piece(next_token, &mut decoder, true, None)
            .context("Failed to decode action token")?;
        output.push_str(&piece);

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
            .add(next_token, *n_past, &[0], true)
            .context("Failed to add sampled token")?;
        *n_past += 1;
        ctx.decode(&mut batch)
            .context("Failed to decode sampled token")?;
    }

    Ok(output)
}

// ---------------------------------------------------------------------------
// Tests — parser only
// ---------------------------------------------------------------------------

#[cfg(test)]
mod smoke {
    //! Manual single-step template/action-format smoke test for the agent loop.
    //! For each candidate GGUF: load it, feed the REAL agent ChatML prompt
    //! (system + first user block with a synthetic Notepad view), sample, and
    //! confirm the model emits parseable action JSON via the real parser. This
    //! catches the "template silent killer" before the full bake-off runs.
    //! Run one with:
    //!   cargo test --release --lib smoke::smoke_qwen35_4b -- --ignored --nocapture
    use super::*;
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::llama_batch::LlamaBatch;
    use crate::llm_text::AddBos;
    use llama_cpp_2::sampling::LlamaSampler;
    use std::num::NonZeroU32;

    fn run_smoke(model_path: &str) {
        let loaded = crate::runtime::load_model(model_path).expect("model load failed");
        let backend = loaded.backend;
        let model = &loaded.model;

        // Synthetic Notepad-like view: the editable Document is annotated
        // can=[type,set_value]; a status-bar label is the trap. A compliant
        // model should target Ob2e1 with set_value (or type).
        let view = "W7a3f Window \"Untitled - Notepad\"\n  \
                    Ob2e1 Document \"Text editor\" can=[type,set_value]\n  \
                    Sx100 StatusBar \"Line 1, Column 1\"\n";
        let user_block =
            build_user_block(Some("open notepad and write hi"), "v1", view, None, None);
        let prompt = format!(
            "{}{}",
            build_system_chatml(SYSTEM_PROMPT),
            build_first_user_chatml(&user_block)
        );

        let tokens = model
            .str_to_token(&prompt, AddBos::Always)
            .expect("tokenize");
        let ctx_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(8192))
            .with_n_batch(2048);
        let mut ctx = model.new_context(backend, ctx_params).expect("ctx create");
        let mut n_past: i32 = 0;
        prefill_into_context(&mut ctx, &tokens, &mut n_past, 2048).expect("prefill");

        let mut sampler = LlamaSampler::greedy();
        let mut decoder = encoding_rs::UTF_8.new_decoder();
        let mut out = String::new();
        let mut batch = LlamaBatch::new(1, 1);
        let mut gen: u32 = 0;
        for _ in 0..1500 {
            let t = sampler.sample(&ctx, -1);
            if model.is_eog_token(t) {
                break;
            }
            gen += 1;
            let piece = model
                .token_to_piece(t, &mut decoder, true, None)
                .unwrap_or_default();
            out.push_str(&piece);
            batch.clear();
            batch.add(t, n_past, &[0], true).expect("batch add");
            n_past += 1;
            if ctx.decode(&mut batch).is_err() {
                break;
            }
            // Cheap early stop once a full actions object likely closed.
            if out.contains("\"actions\"") && out.contains("]}") {
                break;
            }
        }

        let parsed = parse_uia_response(&out);
        println!("=== SMOKE {model_path} ===");
        println!("  recurrent: {}", model_is_recurrent(model_path));
        println!("  gen_tokens: {gen}");
        match &parsed {
            Ok((_, _, actions)) => println!(
                "  parsed_ok: true | actions: {:?}",
                actions.iter().map(|a| a.summarize()).collect::<Vec<_>>()
            ),
            Err(e) => println!("  parsed_ok: false | parse_err: {e}"),
        }
        let tail: String = out
            .chars()
            .rev()
            .take(220)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        println!("  raw_tail: …{tail}");
        assert!(
            parsed.is_ok(),
            "{model_path} did not emit parseable action JSON (template incompat?): {:?}",
            parsed.err()
        );
    }

    fn probe_arch(model_path: &str) {
        let loaded = crate::runtime::load_model(model_path).expect("model load failed");
        let m = &loaded.model;
        println!(
            "ARCH {model_path} :: is_recurrent={} is_hybrid={} -> routes {}",
            m.is_recurrent(),
            m.is_hybrid(),
            if m.is_recurrent() || m.is_hybrid() {
                "RECURRENT"
            } else {
                "TRANSFORMER"
            }
        );
    }

    #[test]
    #[ignore = "manual: load-only arch classification for all 3 candidates"]
    fn probe_all_architectures() {
        probe_arch("C:/models/Llama-3.2-3B-Instruct-Q4_K_M.gguf");
        probe_arch("C:/models/Qwen3.5-4B-Q4_K_M.gguf");
        probe_arch("C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf");
    }

    #[test]
    #[ignore = "manual: needs Qwen3.5-4B GGUF in C:\\models"]
    fn smoke_qwen35_4b() {
        run_smoke("C:/models/Qwen3.5-4B-Q4_K_M.gguf");
    }

    #[test]
    #[ignore = "manual: needs Llama-3.2-3B GGUF in C:\\models"]
    fn smoke_llama32_3b() {
        run_smoke("C:/models/Llama-3.2-3B-Instruct-Q4_K_M.gguf");
    }

    #[test]
    #[ignore = "manual: needs LFM2.5 GGUF in C:\\models"]
    fn smoke_lfm25() {
        run_smoke("C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_recurrent_model_families() {
        assert!(model_is_recurrent(
            "C:/models/LFM2.5-8B-A1B-UD-Q4_K_XL.gguf"
        ));
        assert!(model_is_recurrent("/models/mamba-2.8b.gguf"));
        assert!(model_is_recurrent("rwkv7-world.gguf"));
        // Transformers keep the fast KV-reuse path.
        assert!(!model_is_recurrent("C:/models/Qwen3.5-9B-Q4_K_M.gguf"));
        assert!(!model_is_recurrent(
            "Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf"
        ));
    }

    #[test]
    fn strips_think_blocks_including_malformed() {
        // Complete block before the JSON.
        assert_eq!(
            strip_think_blocks("<think>I should open notepad</think>{\"actions\":[]}"),
            "{\"actions\":[]}"
        );
        // Multiple blocks.
        assert_eq!(
            strip_think_blocks("<think>a</think>x<think>b</think>y"),
            "xy"
        );
        // Unclosed think — model never finished reasoning → nothing left to parse.
        assert_eq!(
            strip_think_blocks("partial <think>still thinking..."),
            "partial"
        );
        // JSON trapped inside think and nothing after → empty (caller retries).
        assert_eq!(strip_think_blocks("<think>{\"actions\":[]}</think>"), "");
        // No think block — passthrough (trimmed).
        assert_eq!(
            strip_think_blocks("  {\"actions\":[]}  "),
            "{\"actions\":[]}"
        );
    }

    #[test]
    fn action_signature_ignores_view_id_so_repeats_match() {
        // Same action on different steps (only the view id changes) → same sig.
        let s1 = normalize_action_signature(
            r#"{"actions":[{"type":"launch_app","target":"notepad"}],"view_id":"v1"}"#,
        );
        let s2 = normalize_action_signature(
            r#"{"actions":[{"type":"launch_app","target":"notepad"}],"view_id":"v7"}"#,
        );
        assert_eq!(s1, s2, "same action across steps must normalize equal");
        // A different action must NOT match.
        let s3 = normalize_action_signature(
            r#"{"actions":[{"type":"type_text","target":"notepad"}],"view_id":"v8"}"#,
        );
        assert_ne!(s1, s3);
    }

    #[test]
    fn parse_uia_response_strips_think_then_parses() {
        let raw = "<think>I'll focus the input then act</think>\n\
                   {\"thinking\":\"go\",\"view_id\":\"v3\",\"action\":{\"type\":\"focus\",\"target\":\"Eabcd\"}}";
        let (_thinking, view_id, actions) = parse_uia_response(raw).unwrap();
        assert_eq!(view_id, "v3");
        assert_eq!(actions.len(), 1);
        // JSON trapped entirely inside the think block → no parseable action.
        assert!(parse_uia_response("<think>{\"actions\":[]}</think>").is_err());
    }

    #[test]
    fn parses_single_action_back_compat() {
        let raw = r#"{"thinking":"focus the input","view_id":"v3","action":{"type":"focus","target":"Eabcd"}}"#;
        let (thinking, view_id, actions) = parse_uia_response(raw).unwrap();
        assert_eq!(thinking, "focus the input");
        assert_eq!(view_id, "v3");
        assert_eq!(actions.len(), 1);
        match &actions[0] {
            UiaAction::Focus { target } => assert_eq!(target, "Eabcd"),
            _ => panic!("expected focus"),
        }
    }

    #[test]
    fn parses_batched_actions() {
        let raw = r#"{
            "thinking": "calc workflow",
            "view_id": "v1",
            "actions": [
                {"type": "key", "key": "win+r"},
                {"type": "wait", "ms": 500},
                {"type": "type", "text": "calc"},
                {"type": "key", "key": "enter"},
                {"type": "click_by_name", "target": "Seven"}
            ]
        }"#;
        let (_, _, actions) = parse_uia_response(raw).unwrap();
        assert_eq!(actions.len(), 5);
        assert!(matches!(&actions[0], UiaAction::Key { key } if key == "win+r"));
        assert!(matches!(&actions[1], UiaAction::Wait { ms } if *ms == 500));
        assert!(matches!(&actions[2], UiaAction::Type { text } if text == "calc"));
        assert!(matches!(&actions[3], UiaAction::Key { key } if key == "enter"));
        assert!(matches!(&actions[4], UiaAction::ClickByName { target } if target == "Seven"));
    }

    #[test]
    fn parses_set_value_with_text() {
        let raw = r#"{"thinking":"","view_id":"v1","actions":[{"type":"set_value","target":"E12","text":"hello"}]}"#;
        let (_, _, actions) = parse_uia_response(raw).unwrap();
        match &actions[0] {
            UiaAction::SetValue { target, text } => {
                assert_eq!(target, "E12");
                assert_eq!(text, "hello");
            }
            _ => panic!("expected set_value"),
        }
    }

    #[test]
    fn parses_click_by_name() {
        let raw = r#"{"thinking":"","view_id":"v1","actions":[{"type":"click_by_name","target":"Equals"}]}"#;
        let (_, _, actions) = parse_uia_response(raw).unwrap();
        match &actions[0] {
            UiaAction::ClickByName { target } => assert_eq!(target, "Equals"),
            _ => panic!("expected click_by_name"),
        }
    }

    #[test]
    fn parses_scroll_with_amount_default() {
        let raw = r#"{"thinking":"","view_id":"v1","actions":[{"type":"scroll","target":"L1","direction":"down"}]}"#;
        let (_, _, actions) = parse_uia_response(raw).unwrap();
        match &actions[0] {
            UiaAction::Scroll {
                target,
                direction,
                amount,
            } => {
                assert_eq!(target, "L1");
                assert_eq!(direction, "down");
                assert_eq!(*amount, 1);
            }
            _ => panic!("expected scroll"),
        }
    }

    #[test]
    fn rejects_focus_without_target() {
        let raw = r#"{"thinking":"","view_id":"v1","actions":[{"type":"focus"}]}"#;
        let err = parse_uia_response(raw).unwrap_err();
        assert!(err.to_string().contains("focus requires 'target'"));
    }

    #[test]
    fn rejects_click_by_name_without_target() {
        let raw = r#"{"thinking":"","view_id":"v1","actions":[{"type":"click_by_name"}]}"#;
        let err = parse_uia_response(raw).unwrap_err();
        assert!(err.to_string().contains("click_by_name requires 'target'"));
    }

    #[test]
    fn rejects_unknown_uia_action_type() {
        let raw = r#"{"thinking":"","view_id":"v1","actions":[{"type":"swipe","target":"X1"}]}"#;
        let err = parse_uia_response(raw).unwrap_err();
        assert!(err.to_string().contains("Unknown action type 'swipe'"));
    }

    #[test]
    fn clamps_wait_ms_uia() {
        // 30s = the new max
        let raw = r#"{"thinking":"","view_id":"v1","actions":[{"type":"wait","ms":30000}]}"#;
        let (_, _, actions) = parse_uia_response(raw).unwrap();
        match &actions[0] {
            UiaAction::Wait { ms } => assert_eq!(*ms, 30_000),
            _ => panic!("expected wait"),
        }
        // exceeds max → clamped down
        let raw_over = r#"{"thinking":"","view_id":"v1","actions":[{"type":"wait","ms":900000}]}"#;
        let (_, _, actions) = parse_uia_response(raw_over).unwrap();
        match &actions[0] {
            UiaAction::Wait { ms } => assert_eq!(*ms, 30_000),
            _ => panic!("expected wait"),
        }
    }

    #[test]
    fn rejects_response_with_no_actions_at_all() {
        let raw = r#"{"thinking":"","view_id":"v1"}"#;
        let err = parse_uia_response(raw).unwrap_err();
        assert!(err.to_string().contains("neither 'actions'"));
    }
}
