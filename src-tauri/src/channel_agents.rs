//! PC-hosted messaging agents.
//!
//! Telegram is a good local-first fit because its official Bot API supports
//! long polling: GreenCube pulls updates while it is running in the tray, so
//! the user does not need to expose a local web server. Secrets and the small
//! amount of resume state live in GreenCube's local SQLite settings table.

use crate::no_window::NoConsoleWindow;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, RecvTimeoutError},
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::AppState;

const TELEGRAM_AGENTS_SETTING: &str = "pro.channel_agents.telegram";
const TELEGRAM_API_ROOT: &str = "https://api.telegram.org";

#[derive(Clone, Default)]
pub struct ChannelAgentRuntime {
    running: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    status_messages: Arc<Mutex<HashMap<String, String>>>,
    /// Serializes task start, restore reservation, stop, and deletion for one
    /// agent before any saved-agent/path lookup.
    coding_agent_gates: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    coding_jobs: Arc<Mutex<HashMap<String, Vec<CodingJobHandle>>>>,
    /// A restore reserves its agent from enqueue until the filesystem
    /// transaction finishes. Existing work ahead of it may finish, but later
    /// same-agent work and deletion cannot overtake the restore.
    coding_restores: Arc<Mutex<HashMap<String, CodingRestoreReservation>>>,
    /// Latest inspectable coding session per agent. Terminal sessions stay
    /// available until the next task (or agent deletion) so reopening the UI
    /// does not lose what just happened.
    coding_sessions: Arc<Mutex<HashMap<String, CodingAgentSessionSnapshot>>>,
}

#[derive(Clone)]
struct CodingJobHandle {
    ticket_id: String,
    stop: Arc<AtomicBool>,
}

#[derive(Clone)]
struct CodingRestoreReservation {
    ticket_id: String,
    cancellation: Arc<AtomicBool>,
    working: bool,
}

const CODING_AGENT_SESSION_EVENT: &str = "coding-agent-session";
const CODING_AGENT_OUTPUT_EVENT: &str = "coding-agent-output";
const CODING_AGENT_VALIDATION_OUTPUT_EVENT: &str = "coding-agent-validation-output";
const MAX_CODING_ACTIVITY: usize = 80;
const MAX_CODING_OUTPUT_PREVIEW_CHARS: usize = 12_000;
const MAX_CODING_VERIFICATION_CHECKS: usize = 12;
const MAX_CODING_VERIFICATION_LOG_CHARS: usize = 6_000;
const TELEGRAM_CODING_PROGRESS_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CodingAgentRuntimeState {
    Waiting,
    Working,
    Stopping,
    Completed,
    Unverified,
    Error,
    Stopped,
}

impl CodingAgentRuntimeState {
    fn is_active(self) -> bool {
        matches!(self, Self::Waiting | Self::Working | Self::Stopping)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingAgentPlanFile {
    pub file_name: String,
    pub language: String,
    pub brief: String,
    /// Lines added and removed once this file has been written. Zero until
    /// then, so a build can show how much it changed rather than only which
    /// files it touched.
    #[serde(default)]
    pub added: usize,
    #[serde(default)]
    pub removed: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingAgentActivity {
    pub kind: String,
    pub message: String,
    pub timestamp_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingAgentVerificationCheck {
    pub cycle: usize,
    pub max_cycles: usize,
    pub task: String,
    pub command: String,
    /// running, passed, failed, skipped, stopped, or timed_out.
    pub state: String,
    pub code: Option<i32>,
    pub log_tail: String,
    pub output_chars: usize,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingAgentSessionSnapshot {
    pub agent_id: String,
    pub job_id: String,
    /// "telegram" when the request arrived through the bot, "code" when it
    /// was assigned from the Code tab.
    pub source: String,
    pub runtime_state: CodingAgentRuntimeState,
    pub prompt: String,
    pub workspace_path: String,
    pub phase: String,
    pub planned_files: Vec<CodingAgentPlanFile>,
    pub current_file: Option<String>,
    pub completed_files: usize,
    pub total_files: usize,
    /// A bounded tail of the current planning/file generation. This is a
    /// monitor only; transactional project files are still written at the end.
    pub output_preview: String,
    pub output_chars: usize,
    pub verification_checks: Vec<CodingAgentVerificationCheck>,
    pub repair_attempt: usize,
    pub max_repair_attempts: usize,
    pub repair_diagnostic: Option<String>,
    pub files_changed: Vec<String>,
    /// Manual mode: prepared changes waiting to be accepted in Vibecoder.
    pub pending_review: Option<crate::code_review::PendingReviewSummary>,
    pub message: String,
    pub queue_position: usize,
    pub queued_at_ms: u64,
    pub started_at_ms: Option<u64>,
    pub updated_at_ms: u64,
    pub activity: Vec<CodingAgentActivity>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingAgentOutputEvent {
    pub agent_id: String,
    pub job_id: String,
    pub file_name: Option<String>,
    pub chunk: String,
    pub output_chars: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingAgentValidationOutputEvent {
    pub agent_id: String,
    pub job_id: String,
    pub cycle: usize,
    pub task: String,
    pub stream: String,
    pub chunk: String,
    pub output_chars: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingAgentTaskStart {
    pub session: CodingAgentSessionSnapshot,
    pub queue_position: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SavedTelegramAgent {
    id: String,
    name: String,
    instructions: String,
    bot_token: String,
    bot_username: String,
    access_mode: String,
    owner_chat_id: Option<i64>,
    enabled: bool,
    /// "messaging" for the normal conversational agent, or "coding" for the
    /// Telegram-only full-project worker.
    #[serde(default)]
    mode: String,
    /// Backend-provisioned project root. Never supplied by Telegram and never
    /// accepted from the frontend.
    #[serde(default)]
    workspace_path: String,
    /// Whether automatic test/build verification is enabled. Even when true,
    /// project-controlled commands may run only in the fail-closed isolated
    /// runner; they are never allowed to fall back to the host.
    #[serde(default)]
    allow_project_commands: bool,
    /// Coding agents must be paired explicitly before disk access is enabled.
    #[serde(default)]
    pairing_code: Option<String>,
    /// Read-only app access ("gmail", "calendar", "github", "notion",
    /// "dropbox") — `#[serde(default)]` so agents saved before this field
    /// existed still load. Only ever honored for `access_mode == "owner"`;
    /// see the gate in `run_telegram_loop`.
    #[serde(default)]
    tools: Vec<String>,
    /// Write actions ("gmail_send", "calendar_create") — same owner-only
    /// gate as `tools`, but each one waits for the person to reply and
    /// confirm before anything real happens (see `PendingChannelAction`).
    #[serde(default)]
    actions: Vec<String>,
    /// "standard" or "expressive" — see `KNOWN_REPLY_STYLES`.
    /// `#[serde(default)]` so agents saved before this field existed still
    /// load (as an empty string, treated as "standard" everywhere it's read).
    #[serde(default)]
    reply_style: String,
    /// A coding agent that lives only on this computer, created by Vibecoder
    /// Code. It has no Telegram bot, so nothing may try to start a Telegram
    /// listener for it. `#[serde(default)]`: every agent saved before this
    /// field existed is a Telegram agent, which is exactly what false means.
    #[serde(default)]
    local_only: bool,
}

/// A drafted write action waiting on the person's next message to say
/// "yes" before it actually runs. Keyed by chat_id in a plain local
/// `HashMap` inside `run_telegram_loop` — each Telegram agent has its own
/// loop and thread, so there's no cross-agent state to share here.
#[derive(Clone)]
enum PendingChannelAction {
    SendEmail {
        to: String,
        subject: String,
        body: String,
    },
    CreateEvent {
        title: String,
        start_rfc3339: String,
        end_rfc3339: String,
        provider: crate::commands::WorkspaceCalendarProvider,
    },
    CreateReminder {
        title: String,
        due_rfc3339: Option<String>,
    },
    CreateGitHubIssue {
        repo: String,
        title: String,
        body: Option<String>,
    },
    CreateNotionPage {
        title: String,
        markdown: Option<String>,
    },
    UploadDropboxFile {
        title: String,
        content: String,
    },
}

/// True for a short, unambiguous "go ahead" reply. Deliberately narrow —
/// anything that isn't clearly a yes (including silence-adjacent replies
/// like "maybe" or a whole new question) is treated as a decline, since the
/// cost of wrongly cancelling a real send is much lower than the cost of
/// wrongly executing one.
fn is_confirmation_reply(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "yes"
            | "y"
            | "yes."
            | "yes!"
            | "confirm"
            | "send it"
            | "do it"
            | "send"
            | "ok"
            | "okay"
            | "sure"
            | "yep"
            | "yeah"
            | "go ahead"
    )
}

/// Scans a channel agent's reply for the `ACTION: ...` block described in
/// `commands::build_agent_action_instructions`. Tolerant of the model
/// putting other text before or after it (small local models don't reliably
/// produce "nothing else"), but requires each field to be a `KEY: value`
/// line following the `ACTION:` line — anything not matching a known key is
/// just ignored rather than corrupting the parse.
fn parse_channel_action_marker(reply: &str) -> Option<(String, HashMap<String, String>)> {
    let lines: Vec<&str> = reply.lines().collect();
    let action_idx = lines.iter().position(|line| {
        line.trim_start()
            .to_ascii_uppercase()
            .starts_with("GREENCUBE_ACTION:")
    })?;
    let action = lines[action_idx]
        .splitn(2, ':')
        .nth(1)?
        .trim()
        .to_ascii_lowercase();
    if action.is_empty() {
        return None;
    }

    let mut fields: HashMap<String, String> = HashMap::new();
    for line in &lines[action_idx + 1..] {
        let Some(colon) = line.find(':') else {
            continue;
        };
        let key = line[..colon].trim().to_ascii_uppercase();
        let value = line[colon + 1..].trim().to_string();
        if !key.is_empty() && !value.is_empty() {
            fields.insert(key, value);
        }
    }
    Some((action, fields))
}

/// Turns a parsed `ACTION:` block into something ready to confirm-and-run,
/// plus the human preview to send back. `Err` means the marker was there but
/// unusable (a missing field, an unresolvable date, no calendar connected)
/// — that message is sent to the person directly instead of the raw
/// marker text, and nothing is queued for confirmation.
fn build_pending_action(
    app: &AppHandle,
    action: &str,
    fields: &HashMap<String, String>,
) -> Result<(PendingChannelAction, String), String> {
    match action {
        "send_email" => {
            let to = fields.get("TO").cloned().ok_or_else(|| {
                "I couldn't tell who to send that email to — try asking again with an email address.".to_string()
            })?;
            let subject = fields
                .get("SUBJECT")
                .cloned()
                .unwrap_or_else(|| "(no subject)".to_string());
            let body = fields.get("BODY").cloned().ok_or_else(|| {
                "I didn't manage to draft that email — try asking again.".to_string()
            })?;
            let preview = format!(
                "I'm ready to send this email:\n\nTo: {to}\nSubject: {subject}\n\n{body}\n\nReply YES to send it, or anything else to cancel."
            );
            Ok((
                PendingChannelAction::SendEmail { to, subject, body },
                preview,
            ))
        }
        "create_event" => {
            let title = fields.get("TITLE").cloned().ok_or_else(|| {
                "I didn't catch what to call that event — try asking again.".to_string()
            })?;
            let start_raw = fields.get("START").ok_or_else(|| {
                "I didn't catch when that event starts — try asking again with a date and time."
                    .to_string()
            })?;
            let start_rfc3339 = model_datetime_to_rfc3339(start_raw).ok_or_else(|| {
                "I couldn't understand that date — try asking again, for example \"tomorrow at 3pm\".".to_string()
            })?;
            let end_raw = fields.get("END");
            let end_rfc3339 = end_raw
                .and_then(|value| model_datetime_to_rfc3339(value))
                .unwrap_or_else(|| start_rfc3339.clone());
            let db = app.state::<AppState>().db.clone();
            let provider = crate::commands::resolve_calendar_write_provider(&db).ok_or_else(|| {
                "Your calendar isn't connected yet — connect Google or Microsoft 365 Calendar in Settings first.".to_string()
            })?;
            let provider_label = match provider {
                crate::commands::WorkspaceCalendarProvider::Google => "Google Calendar",
                crate::commands::WorkspaceCalendarProvider::Microsoft365 => "Outlook Calendar",
                crate::commands::WorkspaceCalendarProvider::AppleICloud => "Apple Calendar",
            };
            let when = match end_raw {
                Some(end) => format!("{start_raw} to {end}"),
                None => start_raw.clone(),
            };
            let preview = format!(
                "I'm ready to add this to your {provider_label}:\n\n{title}\n{when}\n\nReply YES to add it, or anything else to cancel."
            );
            Ok((
                PendingChannelAction::CreateEvent {
                    title,
                    start_rfc3339,
                    end_rfc3339,
                    provider,
                },
                preview,
            ))
        }
        "create_reminder" => {
            let title = fields.get("TITLE").cloned().ok_or_else(|| {
                "I didn't catch what to call that reminder — try asking again.".to_string()
            })?;
            let due_raw = fields.get("DUE");
            let due_rfc3339 = due_raw.and_then(|value| model_datetime_to_rfc3339(value));
            let preview = match due_raw {
                Some(raw) if due_rfc3339.is_some() => format!(
                    "I'm ready to add this reminder:\n\n{title}\nDue {raw}\n\nReply YES to add it, or anything else to cancel."
                ),
                _ => format!(
                    "I'm ready to add this reminder:\n\n{title}\n\nReply YES to add it, or anything else to cancel."
                ),
            };
            Ok((
                PendingChannelAction::CreateReminder { title, due_rfc3339 },
                preview,
            ))
        }
        "create_github_issue" => {
            let repo = fields.get("REPO").cloned().ok_or_else(|| {
                "I didn't catch which repo — try asking again with something like owner/repo."
                    .to_string()
            })?;
            let title = fields.get("TITLE").cloned().ok_or_else(|| {
                "I didn't catch a title for that issue — try asking again.".to_string()
            })?;
            let body = fields.get("BODY").cloned();
            let body_preview = body
                .as_deref()
                .map(|value| format!("\n\n{value}"))
                .unwrap_or_default();
            let preview = format!(
                "I'm ready to open this GitHub issue in {repo}:\n\n{title}{body_preview}\n\nReply YES to create it, or anything else to cancel."
            );
            Ok((
                PendingChannelAction::CreateGitHubIssue { repo, title, body },
                preview,
            ))
        }
        "create_notion_page" => {
            let title = fields.get("TITLE").cloned().ok_or_else(|| {
                "I didn't catch a title for that page — try asking again.".to_string()
            })?;
            let markdown = fields.get("BODY").cloned();
            let preview = format!(
                "I'm ready to create this Notion page:\n\n{title}\n\nReply YES to create it, or anything else to cancel."
            );
            Ok((
                PendingChannelAction::CreateNotionPage { title, markdown },
                preview,
            ))
        }
        "upload_dropbox_file" => {
            let title = fields.get("TITLE").cloned().ok_or_else(|| {
                "I didn't catch a name for that file — try asking again.".to_string()
            })?;
            let content = fields.get("BODY").cloned().ok_or_else(|| {
                "I didn't catch what to put in that file — try asking again.".to_string()
            })?;
            let preview = format!(
                "I'm ready to upload \"{title}\" to your Dropbox.\n\nReply YES to upload it, or anything else to cancel."
            );
            Ok((
                PendingChannelAction::UploadDropboxFile { title, content },
                preview,
            ))
        }
        _ => Err(
            "I tried to do something I don't actually support here — let's try that differently."
                .to_string(),
        ),
    }
}

/// "YYYY-MM-DD HH:MM" (what the model was asked for) -> RFC3339 UTC. Assumes
/// the value is already in the owner's intended timezone and just relabels
/// it UTC — there's no timezone negotiation with a Telegram message, so this
/// is a known, accepted simplification rather than a bug: the same
/// assumption `format_ics_datetime`-adjacent code elsewhere in this app
/// makes when it has no better signal.
fn model_datetime_to_rfc3339(value: &str) -> Option<String> {
    let value = value.trim();
    let (date, time) = value.split_once(' ')?;
    let date_parts: Vec<&str> = date.split('-').collect();
    if date_parts.len() != 3 {
        return None;
    }
    let time_parts: Vec<&str> = time.split(':').collect();
    if time_parts.is_empty() {
        return None;
    }
    let hour = time_parts[0];
    let minute = time_parts.get(1).copied().unwrap_or("00");
    Some(format!(
        "{}-{}-{}T{}:{}:00Z",
        date_parts[0], date_parts[1], date_parts[2], hour, minute
    ))
}

#[derive(Clone, Debug, Serialize)]
pub struct TelegramConnectionResult {
    pub ok: bool,
    pub username: String,
    pub display_name: String,
    pub message: String,
}

pub(crate) struct TelegramAutomationDeliveryTarget {
    token: String,
    chat_id: i64,
    account_label: String,
}

fn select_telegram_automation_delivery_agent<'a>(
    agents: &'a [SavedTelegramAgent],
    agent_id: Option<&str>,
) -> Result<&'a SavedTelegramAgent, String> {
    let agent_id = agent_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "Choose a private Telegram messaging agent for this automation.".to_string()
        })?;
    let agent = agents
        .iter()
        .find(|agent| agent.id == agent_id)
        .ok_or_else(|| {
            "The selected Telegram delivery agent no longer exists. Edit the automation and choose another one."
                .to_string()
        })?;
    if normalized_agent_mode(&agent.mode) != "messaging" {
        return Err(
            "Coding agents cannot be used as automation delivery destinations.".to_string(),
        );
    }
    if agent.access_mode != "owner" {
        return Err("Telegram automation delivery requires an agent set to Only me.".to_string());
    }
    if !agent.enabled {
        return Err(
            "Turn on the selected Telegram agent before running this automation.".to_string(),
        );
    }
    if agent.owner_chat_id.is_none() {
        return Err(
            "Open the selected Telegram bot and press Start once so GreenCube knows where to deliver automation results."
                .to_string(),
        );
    }
    if agent.bot_token.trim().is_empty() {
        return Err(
            "Reconnect the selected Telegram bot before running this automation.".to_string(),
        );
    }
    Ok(agent)
}

pub(crate) fn prepare_telegram_automation_delivery(
    state: &AppState,
    agent_id: Option<&str>,
) -> Result<TelegramAutomationDeliveryTarget, String> {
    let agents = load_saved_agents(state)?;
    let agent = select_telegram_automation_delivery_agent(&agents, agent_id)?;
    Ok(TelegramAutomationDeliveryTarget {
        token: agent.bot_token.clone(),
        chat_id: agent.owner_chat_id.expect("validated above"),
        account_label: format!("@{}", agent.bot_username),
    })
}

pub(crate) fn deliver_telegram_automation_output(
    target: TelegramAutomationDeliveryTarget,
    automation_name: &str,
    result: &str,
) -> Result<String, String> {
    let result = result.trim();
    if result.is_empty() {
        return Err("The automation produced no result to send to Telegram.".to_string());
    }
    let text = format!("{}\n\n{}", automation_name.trim(), result);
    let client = telegram_client(false)?;
    send_telegram_text(&client, &target.token, target.chat_id, &text).map_err(|error| {
        if text.chars().count() > 3_800 {
            format!(
                "Telegram delivery may be partial: {error}. Check the chat before retrying so a delivered first part is not duplicated."
            )
        } else {
            format!("Telegram delivery failed: {error}")
        }
    })?;
    Ok(target.account_label)
}

#[derive(Clone, Debug, Serialize)]
pub struct ChannelAgentStatus {
    pub agent_id: String,
    pub channel: String,
    pub running: bool,
    pub connected: bool,
    pub account_label: String,
    pub access_mode: String,
    pub owner_claimed: bool,
    pub mode: String,
    pub workspace_path: Option<String>,
    pub pairing_code: Option<String>,
    pub status_message: String,
}

#[derive(Clone, Debug, Serialize)]
struct ChannelAgentStatusEvent {
    agent_id: String,
    running: bool,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
struct ChannelAgentActivityEvent {
    agent_id: String,
    kind: String,
    message: String,
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
struct TelegramEnvelope<T> {
    ok: bool,
    result: Option<T>,
    description: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct TelegramBotIdentity {
    first_name: String,
    username: Option<String>,
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn push_coding_activity(
    session: &mut CodingAgentSessionSnapshot,
    kind: impl Into<String>,
    message: impl Into<String>,
) {
    session.activity.push(CodingAgentActivity {
        kind: kind.into(),
        message: message.into(),
        timestamp_ms: unix_timestamp_ms(),
    });
    if session.activity.len() > MAX_CODING_ACTIVITY {
        session
            .activity
            .drain(..session.activity.len() - MAX_CODING_ACTIVITY);
    }
}

fn bounded_char_tail(value: &str, max_chars: usize) -> String {
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_string();
    }
    value.chars().skip(count - max_chars).collect()
}

fn bounded_output_tail(value: &str) -> String {
    bounded_char_tail(value, MAX_CODING_OUTPUT_PREVIEW_CHARS)
}

fn emit_coding_session(app: &AppHandle, session: &CodingAgentSessionSnapshot) {
    let _ = app.emit(CODING_AGENT_SESSION_EVENT, session.clone());
}

fn apply_live_queue_position(
    session: &mut CodingAgentSessionSnapshot,
    snapshot: &crate::work_queue::WorkQueueSnapshot,
) {
    if !session.runtime_state.is_active() {
        return;
    }
    if let Some(item) = snapshot.items.iter().find(|item| item.id == session.job_id) {
        session.queue_position = item.queue_position;
        if session.started_at_ms.is_none() {
            session.started_at_ms = item.started_at_ms;
        }
        if session.runtime_state != CodingAgentRuntimeState::Stopping {
            session.runtime_state = match item.runtime_state {
                crate::work_queue::WorkRuntimeState::Waiting => CodingAgentRuntimeState::Waiting,
                crate::work_queue::WorkRuntimeState::Working => CodingAgentRuntimeState::Working,
                _ => session.runtime_state,
            };
            if item.runtime_state == crate::work_queue::WorkRuntimeState::Working
                && session.phase == "queued"
            {
                session.phase = "starting".to_string();
                session.message = "Coding task is starting".to_string();
            }
        }
    }
}

fn coding_agent_operation_gate(
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
) -> Result<Arc<Mutex<()>>, String> {
    let mut gates = runtime
        .coding_agent_gates
        .lock()
        .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;
    Ok(gates
        .entry(agent_id.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone())
}

impl ChannelAgentRuntime {
    fn has_active_coding_session(&self, agent_id: &str) -> bool {
        self.coding_sessions
            .lock()
            .ok()
            .and_then(|sessions| sessions.get(agent_id).cloned())
            .is_some_and(|session| session.runtime_state.is_active())
    }

    fn coding_session(&self, agent_id: &str) -> Option<CodingAgentSessionSnapshot> {
        self.coding_sessions
            .lock()
            .ok()
            .and_then(|sessions| sessions.get(agent_id).cloned())
    }

    fn coding_session_with_live_queue(
        &self,
        agent_id: &str,
        coordinator: &crate::work_queue::WorkCoordinator,
    ) -> Option<CodingAgentSessionSnapshot> {
        let mut session = self.coding_session(agent_id)?;
        if let Ok(snapshot) = coordinator.snapshot() {
            apply_live_queue_position(&mut session, &snapshot);
        }
        Some(session)
    }

    fn begin_coding_session(
        &self,
        app: &AppHandle,
        agent_id: &str,
        job_id: &str,
        source: &str,
        prompt: &str,
        workspace_path: &str,
        runtime_state: CodingAgentRuntimeState,
        queue_position: usize,
    ) -> Result<CodingAgentSessionSnapshot, String> {
        let now = unix_timestamp_ms();
        let mut sessions = self
            .coding_sessions
            .lock()
            .map_err(|_| "Coding agent session state is unavailable.".to_string())?;
        if sessions
            .get(agent_id)
            .is_some_and(|session| session.runtime_state.is_active())
        {
            return Err(
                "This coding agent already has a queued or working task. Stop it or wait for it to finish."
                    .to_string(),
            );
        }
        let message = if runtime_state == CodingAgentRuntimeState::Waiting {
            format!("Waiting in the shared queue at position {queue_position}")
        } else {
            "Starting the coding task".to_string()
        };
        let mut session = CodingAgentSessionSnapshot {
            agent_id: agent_id.to_string(),
            job_id: job_id.to_string(),
            source: source.to_string(),
            runtime_state,
            prompt: prompt.trim().to_string(),
            workspace_path: workspace_path.to_string(),
            phase: if runtime_state == CodingAgentRuntimeState::Waiting {
                "queued".to_string()
            } else {
                "starting".to_string()
            },
            planned_files: Vec::new(),
            current_file: None,
            completed_files: 0,
            total_files: 0,
            output_preview: String::new(),
            output_chars: 0,
            verification_checks: Vec::new(),
            repair_attempt: 0,
            max_repair_attempts: 0,
            repair_diagnostic: None,
            files_changed: Vec::new(),
            pending_review: None,
            message: message.clone(),
            queue_position,
            queued_at_ms: now,
            started_at_ms: (runtime_state == CodingAgentRuntimeState::Working).then_some(now),
            updated_at_ms: now,
            activity: Vec::new(),
        };
        push_coding_activity(
            &mut session,
            if runtime_state == CodingAgentRuntimeState::Waiting {
                "waiting"
            } else {
                "working"
            },
            message,
        );
        sessions.insert(agent_id.to_string(), session.clone());
        drop(sessions);
        emit_coding_session(app, &session);
        Ok(session)
    }

    fn update_coding_session(
        &self,
        app: &AppHandle,
        agent_id: &str,
        job_id: &str,
        update: impl FnOnce(&mut CodingAgentSessionSnapshot),
    ) -> Option<CodingAgentSessionSnapshot> {
        let mut sessions = self.coding_sessions.lock().ok()?;
        let session = sessions.get_mut(agent_id)?;
        if session.job_id != job_id {
            return None;
        }
        update(session);
        session.updated_at_ms = unix_timestamp_ms().max(session.updated_at_ms.saturating_add(1));
        let snapshot = session.clone();
        drop(sessions);
        emit_coding_session(app, &snapshot);
        Some(snapshot)
    }

    fn mark_coding_session_working(&self, app: &AppHandle, agent_id: &str, job_id: &str) {
        self.update_coding_session(app, agent_id, job_id, |session| {
            if session.runtime_state == CodingAgentRuntimeState::Stopping {
                return;
            }
            session.runtime_state = CodingAgentRuntimeState::Working;
            session.phase = "starting".to_string();
            session.queue_position = 1;
            session.started_at_ms.get_or_insert_with(unix_timestamp_ms);
            session.message = "Coding task is starting".to_string();
            push_coding_activity(session, "working", "Coding task acquired the local worker");
        });
    }

    fn apply_project_progress(
        &self,
        app: &AppHandle,
        agent_id: &str,
        job_id: &str,
        progress: crate::pro_code::ProjectProgressEvent,
    ) {
        match progress {
            crate::pro_code::ProjectProgressEvent::Planning => {
                self.update_coding_session(app, agent_id, job_id, |session| {
                    if session.runtime_state == CodingAgentRuntimeState::Stopping {
                        return;
                    }
                    let repairing = session.repair_attempt > 0;
                    session.phase = if repairing { "repairing" } else { "planning" }.to_string();
                    session.current_file = None;
                    session.completed_files = 0;
                    session.output_preview.clear();
                    session.output_chars = 0;
                    session.message = if repairing {
                        format!(
                            "Planning repair attempt {} of {}",
                            session.repair_attempt, session.max_repair_attempts
                        )
                    } else {
                        "Planning the complete project".to_string()
                    };
                    push_coding_activity(
                        session,
                        if repairing { "repairing" } else { "planning" },
                        if repairing {
                            "Inspecting the saved project and planning a validation repair"
                        } else {
                            "Planning the files and implementation"
                        },
                    );
                });
            }
            crate::pro_code::ProjectProgressEvent::PlanReady { files } => {
                self.update_coding_session(app, agent_id, job_id, move |session| {
                    if session.runtime_state == CodingAgentRuntimeState::Stopping {
                        return;
                    }
                    session.planned_files = files
                        .into_iter()
                        .map(|file| CodingAgentPlanFile {
                            file_name: file.file_name,
                            language: file.language,
                            brief: file.brief,
                            added: 0,
                            removed: 0,
                        })
                        .collect();
                    session.total_files = session.planned_files.len();
                    session.completed_files = 0;
                    let repairing = session.repair_attempt > 0;
                    session.phase = if repairing { "repairing" } else { "planned" }.to_string();
                    session.output_preview.clear();
                    session.output_chars = 0;
                    session.message = if repairing {
                        format!(
                            "Repair plan has {} {}",
                            session.total_files,
                            if session.total_files == 1 {
                                "file"
                            } else {
                                "files"
                            }
                        )
                    } else {
                        format!(
                            "Planned {} project {}",
                            session.total_files,
                            if session.total_files == 1 {
                                "file"
                            } else {
                                "files"
                            }
                        )
                    };
                    let message = session.message.clone();
                    push_coding_activity(
                        session,
                        if repairing { "repairing" } else { "planned" },
                        message,
                    );
                });
            }
            crate::pro_code::ProjectProgressEvent::FileStarted { index, total, file } => {
                self.update_coding_session(app, agent_id, job_id, move |session| {
                    if session.runtime_state == CodingAgentRuntimeState::Stopping {
                        return;
                    }
                    let repairing = session.repair_attempt > 0;
                    session.phase = if repairing { "repairing" } else { "writing" }.to_string();
                    session.current_file = Some(file.file_name.clone());
                    session.completed_files = index;
                    session.total_files = total;
                    session.output_preview.clear();
                    session.output_chars = 0;
                    session.message = format!(
                        "{} {} ({} of {})",
                        if repairing { "Repairing" } else { "Writing" },
                        file.file_name,
                        index + 1,
                        total
                    );
                    let message = session.message.clone();
                    push_coding_activity(
                        session,
                        if repairing { "repairing" } else { "writing" },
                        message,
                    );
                });
            }
            crate::pro_code::ProjectProgressEvent::Note { text } => {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    self.update_coding_session(app, agent_id, job_id, move |session| {
                        push_coding_activity(session, "note", text);
                    });
                }
            }
            crate::pro_code::ProjectProgressEvent::Output { chunk } => {
                let mut sessions = match self.coding_sessions.lock() {
                    Ok(sessions) => sessions,
                    Err(_) => return,
                };
                let Some(session) = sessions.get_mut(agent_id) else {
                    return;
                };
                if session.job_id != job_id {
                    return;
                }
                session.output_chars = session.output_chars.saturating_add(chunk.chars().count());
                session.output_preview.push_str(&chunk);
                session.output_preview = bounded_output_tail(&session.output_preview);
                session.updated_at_ms =
                    unix_timestamp_ms().max(session.updated_at_ms.saturating_add(1));
                let event = CodingAgentOutputEvent {
                    agent_id: agent_id.to_string(),
                    job_id: job_id.to_string(),
                    file_name: session.current_file.clone(),
                    chunk,
                    output_chars: session.output_chars,
                };
                drop(sessions);
                let _ = app.emit(CODING_AGENT_OUTPUT_EVENT, event);
            }
            crate::pro_code::ProjectProgressEvent::FileFinished {
                index,
                total,
                file,
                added,
                removed,
            } => {
                self.update_coding_session(app, agent_id, job_id, move |session| {
                    if session.runtime_state == CodingAgentRuntimeState::Stopping {
                        return;
                    }
                    session.completed_files = index + 1;
                    session.total_files = total;
                    if let Some(entry) = session
                        .planned_files
                        .iter_mut()
                        .find(|planned| planned.file_name == file.file_name)
                    {
                        entry.added = added;
                        entry.removed = removed;
                    }
                    session.message = format!("Prepared {}", file.file_name);
                    push_coding_activity(
                        session,
                        "prepared",
                        format!(
                            "Prepared {} (+{added} −{removed}) ({} of {})",
                            file.file_name,
                            index + 1,
                            total
                        ),
                    );
                });
            }
            crate::pro_code::ProjectProgressEvent::VerificationSkipped { reason } => {
                self.update_coding_session(app, agent_id, job_id, move |session| {
                    if session.runtime_state == CodingAgentRuntimeState::Stopping {
                        return;
                    }
                    session.phase = "verification-skipped".to_string();
                    session.current_file = None;
                    if let Some(check) = session
                        .verification_checks
                        .iter_mut()
                        .rev()
                        .find(|check| check.state == "running")
                    {
                        check.state = "skipped".to_string();
                        check.code = None;
                    }
                    session.message = reason.clone();
                    push_coding_activity(session, "verification-skipped", reason);
                });
            }
            crate::pro_code::ProjectProgressEvent::VerificationStarted {
                cycle,
                max_cycles,
                task,
                command,
            } => {
                self.update_coding_session(app, agent_id, job_id, move |session| {
                    if session.runtime_state == CodingAgentRuntimeState::Stopping {
                        return;
                    }
                    session.phase = "verification".to_string();
                    session.current_file = None;
                    session.max_repair_attempts = max_cycles.saturating_sub(1);
                    session.message =
                        format!("Running {task} verification (cycle {cycle} of {max_cycles})");
                    session
                        .verification_checks
                        .push(CodingAgentVerificationCheck {
                            cycle,
                            max_cycles,
                            task: task.clone(),
                            command,
                            state: "running".to_string(),
                            code: None,
                            log_tail: String::new(),
                            output_chars: 0,
                            duration_ms: None,
                        });
                    if session.verification_checks.len() > MAX_CODING_VERIFICATION_CHECKS {
                        session.verification_checks.drain(
                            ..session.verification_checks.len() - MAX_CODING_VERIFICATION_CHECKS,
                        );
                    }
                    let message = session.message.clone();
                    push_coding_activity(session, "verification", message);
                });
            }
            crate::pro_code::ProjectProgressEvent::VerificationOutput {
                cycle,
                task,
                stream,
                chunk,
            } => {
                let mut sessions = match self.coding_sessions.lock() {
                    Ok(sessions) => sessions,
                    Err(_) => return,
                };
                let Some(session) = sessions.get_mut(agent_id) else {
                    return;
                };
                if session.job_id != job_id {
                    return;
                }
                let Some(check) = session
                    .verification_checks
                    .iter_mut()
                    .rev()
                    .find(|check| check.cycle == cycle && check.task == task)
                else {
                    return;
                };
                check.output_chars = check.output_chars.saturating_add(chunk.chars().count());
                check.log_tail.push_str(&chunk);
                check.log_tail =
                    bounded_char_tail(&check.log_tail, MAX_CODING_VERIFICATION_LOG_CHARS);
                let output_chars = check.output_chars;
                session.updated_at_ms =
                    unix_timestamp_ms().max(session.updated_at_ms.saturating_add(1));
                let event = CodingAgentValidationOutputEvent {
                    agent_id: agent_id.to_string(),
                    job_id: job_id.to_string(),
                    cycle,
                    task,
                    stream,
                    chunk,
                    output_chars,
                };
                drop(sessions);
                let _ = app.emit(CODING_AGENT_VALIDATION_OUTPUT_EVENT, event);
            }
            crate::pro_code::ProjectProgressEvent::VerificationFinished {
                cycle,
                task,
                success,
                code,
                stopped,
                timed_out,
                duration_ms,
                message,
            } => {
                self.update_coding_session(app, agent_id, job_id, move |session| {
                    let state = if stopped {
                        "stopped"
                    } else if timed_out {
                        "timed_out"
                    } else if success {
                        "passed"
                    } else {
                        "failed"
                    };
                    if let Some(check) = session
                        .verification_checks
                        .iter_mut()
                        .rev()
                        .find(|check| check.cycle == cycle && check.task == task)
                    {
                        check.state = state.to_string();
                        check.code = code;
                        check.duration_ms = Some(duration_ms);
                    }
                    if session.runtime_state != CodingAgentRuntimeState::Stopping {
                        session.phase = "verification".to_string();
                        session.current_file = None;
                        session.message = message.clone();
                    }
                    push_coding_activity(
                        session,
                        if success {
                            "verification-passed"
                        } else {
                            "verification-failed"
                        },
                        message,
                    );
                });
            }
            crate::pro_code::ProjectProgressEvent::RepairStarted {
                attempt,
                max_attempts,
                failed_task,
                diagnostic,
            } => {
                self.update_coding_session(app, agent_id, job_id, move |session| {
                    if session.runtime_state == CodingAgentRuntimeState::Stopping {
                        return;
                    }
                    session.phase = "repairing".to_string();
                    session.current_file = None;
                    session.repair_attempt = attempt;
                    session.max_repair_attempts = max_attempts;
                    session.repair_diagnostic = Some(bounded_char_tail(
                        &diagnostic,
                        MAX_CODING_VERIFICATION_LOG_CHARS,
                    ));
                    session.message = format!(
                        "Repairing after {failed_task} failed (attempt {attempt} of {max_attempts})"
                    );
                    let message = session.message.clone();
                    push_coding_activity(session, "repairing", message);
                });
            }
        }
    }

    fn finish_coding_session(
        &self,
        app: &AppHandle,
        agent_id: &str,
        job_id: &str,
        runtime_state: CodingAgentRuntimeState,
        files_changed: Vec<String>,
        message: String,
    ) -> Option<CodingAgentSessionSnapshot> {
        self.update_coding_session(app, agent_id, job_id, move |session| {
            session.runtime_state = runtime_state;
            if !(runtime_state == CodingAgentRuntimeState::Unverified
                && session.phase == "verification-skipped")
            {
                session.phase = match runtime_state {
                    CodingAgentRuntimeState::Completed => "completed",
                    CodingAgentRuntimeState::Unverified => "unverified",
                    CodingAgentRuntimeState::Stopped => "stopped",
                    CodingAgentRuntimeState::Error => "error",
                    _ => "finished",
                }
                .to_string();
            }
            session.current_file = None;
            if matches!(
                runtime_state,
                CodingAgentRuntimeState::Completed | CodingAgentRuntimeState::Unverified
            ) {
                session.repair_diagnostic = None;
            }
            // A build that worked has no message (see spawn_local_coding_job);
            // its row in the activity list still says what happened.
            let row = if message.is_empty() {
                format!("Saved {} {}.", files_changed.len(), if files_changed.len() == 1 { "file" } else { "files" })
            } else {
                message.clone()
            };
            session.files_changed = files_changed;
            session.message = message;
            push_coding_activity(
                session,
                match runtime_state {
                    CodingAgentRuntimeState::Completed => "completed",
                    CodingAgentRuntimeState::Unverified => "unverified",
                    CodingAgentRuntimeState::Stopped => "stopped",
                    CodingAgentRuntimeState::Error => "error",
                    _ => "finished",
                },
                row,
            );
        })
    }

    fn mark_coding_session_stopping(
        &self,
        app: &AppHandle,
        agent_id: &str,
    ) -> Option<CodingAgentSessionSnapshot> {
        let job_id =
            self.coding_sessions.lock().ok().and_then(|sessions| {
                sessions.get(agent_id).map(|session| session.job_id.clone())
            })?;
        self.update_coding_session(app, agent_id, &job_id, |session| {
            if session.runtime_state.is_active() {
                session.runtime_state = CodingAgentRuntimeState::Stopping;
                session.phase = "stopping".to_string();
                session.message = "Stopping safely after the current model step".to_string();
                push_coding_activity(
                    session,
                    "stopping",
                    "Stop requested; no partial project will be written",
                );
            }
        })
    }

    fn stop_expected_coding_session(
        &self,
        app: &AppHandle,
        agent_id: &str,
        job_id: &str,
    ) -> Result<Option<CodingAgentSessionSnapshot>, String> {
        // Hold the job registry until the matching session is marked so the
        // requested ticket cannot finish and be replaced by a newer one in
        // between validation and cancellation.
        let jobs = self
            .coding_jobs
            .lock()
            .map_err(|_| "Coding-agent task state is unavailable.".to_string())?;
        let Some(handle) = jobs
            .get(agent_id)
            .and_then(|agent_jobs| agent_jobs.iter().find(|job| job.ticket_id == job_id))
        else {
            return Ok(None);
        };
        let mut sessions = self
            .coding_sessions
            .lock()
            .map_err(|_| "Coding agent session state is unavailable.".to_string())?;
        let Some(session) = sessions
            .get_mut(agent_id)
            .filter(|session| session.job_id == job_id && session.runtime_state.is_active())
        else {
            return Ok(None);
        };

        handle.stop.store(true, Ordering::SeqCst);
        session.runtime_state = CodingAgentRuntimeState::Stopping;
        session.phase = "stopping".to_string();
        session.message = "Stopping safely after the current model step".to_string();
        push_coding_activity(
            session,
            "stopping",
            "Stop requested; no partial project will be written",
        );
        session.updated_at_ms = unix_timestamp_ms().max(session.updated_at_ms.saturating_add(1));
        let snapshot = session.clone();
        drop(sessions);
        drop(jobs);
        emit_coding_session(app, &snapshot);
        Ok(Some(snapshot))
    }

    fn coding_sessions(
        &self,
        coordinator: &crate::work_queue::WorkCoordinator,
    ) -> Result<Vec<CodingAgentSessionSnapshot>, String> {
        let mut sessions = self
            .coding_sessions
            .lock()
            .map_err(|_| "Coding agent session state is unavailable.".to_string())?
            .values()
            .cloned()
            .collect::<Vec<_>>();
        if let Ok(snapshot) = coordinator.snapshot() {
            for session in &mut sessions {
                apply_live_queue_position(session, &snapshot);
            }
        }
        sessions.sort_by(|left, right| right.updated_at_ms.cmp(&left.updated_at_ms));
        Ok(sessions)
    }

    fn remove_coding_session(&self, agent_id: &str) {
        if let Ok(mut sessions) = self.coding_sessions.lock() {
            sessions.remove(agent_id);
        }
    }
}

fn telegram_client(long_poll: bool) -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(if long_poll { 40 } else { 18 }))
        .user_agent("GreenCube/0.1 channel-agent")
        .build()
        .map_err(|_| "Could not prepare the Telegram connection.".to_string())
}

fn telegram_call<T: DeserializeOwned>(
    client: &Client,
    token: &str,
    method: &str,
    form: &[(&str, String)],
) -> Result<T, String> {
    let url = format!("{TELEGRAM_API_ROOT}/bot{token}/{method}");
    let response = client.post(url).form(form).send().map_err(|_| {
        "Telegram could not be reached. Check the internet connection and try again.".to_string()
    })?;
    let body = response
        .text()
        .map_err(|_| "Telegram returned an unreadable response.".to_string())?;
    let envelope = serde_json::from_str::<TelegramEnvelope<T>>(&body)
        .map_err(|_| "Telegram returned an unreadable response.".to_string())?;
    if !envelope.ok {
        return Err(envelope
            .description
            .unwrap_or_else(|| "Telegram rejected this request.".to_string()));
    }
    envelope
        .result
        .ok_or_else(|| "Telegram returned an empty response.".to_string())
}

fn validate_bot_token(token: &str) -> Result<TelegramBotIdentity, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("Paste the bot token from BotFather.".to_string());
    }
    if token.contains(char::is_whitespace) {
        return Err("The bot token should not contain spaces.".to_string());
    }
    let client = telegram_client(false)?;
    telegram_call(&client, token, "getMe", &[]).map_err(|error| {
        let lower = crate::text_safe::lower(&error);
        if lower.contains("unauthorized") || lower.contains("not found") {
            "That token did not work. Copy a fresh token from BotFather and try again.".to_string()
        } else {
            error
        }
    })
}

fn load_saved_agents(state: &AppState) -> Result<Vec<SavedTelegramAgent>, String> {
    let db = state.db.lock().map_err(|e| format!("DB lock error: {e}"))?;
    let raw = db
        .get_app_setting_value(TELEGRAM_AGENTS_SETTING)
        .map_err(|e| e.to_string())?;
    match raw {
        Some(raw) => serde_json::from_str(&raw)
            .map_err(|_| "Saved Telegram agents could not be read.".to_string()),
        None => Ok(Vec::new()),
    }
}

fn save_saved_agents(state: &AppState, agents: &[SavedTelegramAgent]) -> Result<(), String> {
    let encoded = serde_json::to_string(agents).map_err(|e| e.to_string())?;
    let db = state.db.lock().map_err(|e| format!("DB lock error: {e}"))?;
    db.set_app_setting_value(TELEGRAM_AGENTS_SETTING, Some(&encoded))
        .map_err(|e| e.to_string())
}

static SAVED_AGENTS_WRITE_LOCK: Mutex<()> = Mutex::new(());

fn update_saved_agents<T>(
    state: &AppState,
    update: impl FnOnce(&mut Vec<SavedTelegramAgent>) -> Result<T, String>,
) -> Result<T, String> {
    let _guard = SAVED_AGENTS_WRITE_LOCK
        .lock()
        .map_err(|_| "Saved Telegram agent state is unavailable.".to_string())?;
    let mut agents = load_saved_agents(state)?;
    let result = update(&mut agents)?;
    save_saved_agents(state, &agents)?;
    Ok(result)
}

fn upsert_saved_agent(state: &AppState, config: SavedTelegramAgent) -> Result<(), String> {
    update_saved_agents(state, move |agents| {
        if let Some(existing) = agents.iter_mut().find(|agent| agent.id == config.id) {
            *existing = config;
        } else {
            agents.push(config);
        }
        Ok(())
    })
}

fn normalized_agent_mode(mode: &str) -> &'static str {
    if mode == "coding" {
        "coding"
    } else {
        "messaging"
    }
}

fn safe_workspace_segment(agent_id: &str) -> String {
    let unchanged = !agent_id.is_empty()
        && agent_id.len() <= 96
        && agent_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    if unchanged {
        return agent_id.to_string();
    }

    let value = agent_id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .take(64)
        .collect::<String>();
    // FNV-1a is small, deterministic across launches, and sufficient here:
    // the hash is only disambiguating filesystem-safe/truncated IDs, not
    // protecting a secret.
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in agent_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!(
        "{}-{hash:016x}",
        if value.is_empty() { "agent" } else { &value }
    )
}

/// Give each coding agent a stable, inspectable project directory while
/// keeping Telegram completely unable to choose an arbitrary filesystem root.
/// The message at the end of a build, with what the engine said on the way
/// ("open it in Chrome", "want sound?") under it, instead of thrown away.
fn with_engine_notes(message: String) -> String {
    match crate::pro_code::take_engine_notes() {
        Some(notes) => format!("{message}\n\n{notes}"),
        None => message,
    }
}

fn provision_coding_workspace(app: &AppHandle, agent_id: &str) -> Result<String, String> {
    let app_data = app
        .path()
        .app_data_dir().map(crate::data_dir_override)
        .map_err(|error| format!("Could not resolve GreenCube's data folder: {error}"))?;
    let root: PathBuf = app_data
        .join("coding-agents")
        .join(safe_workspace_segment(agent_id))
        .join("Desktop");
    std::fs::create_dir_all(&root)
        .map_err(|error| format!("Could not create the coding workspace: {error}"))?;
    root.canonicalize()
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|error| format!("Could not resolve the coding workspace: {error}"))
}

fn resolve_saved_coding_workspace(
    state: &AppState,
    app: &AppHandle,
    agent_id: &str,
) -> Result<String, String> {
    let agents = load_saved_agents(state)?;
    let agent = agents
        .iter()
        .find(|agent| agent.id == agent_id)
        .ok_or_else(|| "That coding agent no longer exists.".to_string())?;
    if normalized_agent_mode(&agent.mode) != "coding" {
        return Err("Checkpoint history is only available for coding agents.".to_string());
    }

    // Never accept a workspace path from the frontend (or trust a stale,
    // hand-edited value in settings). The authoritative directory is derived
    // from the app data root and the saved agent id on every request.
    let expected = provision_coding_workspace(app, agent_id)?;
    if !agent.workspace_path.trim().is_empty() {
        let saved = PathBuf::from(&agent.workspace_path)
            .canonicalize()
            .map_err(|_| "The saved coding workspace is no longer available.".to_string())?;
        let expected_path = PathBuf::from(&expected)
            .canonicalize()
            .map_err(|_| "The coding workspace is no longer available.".to_string())?;
        if saved != expected_path {
            return Err(
                "The saved coding workspace does not match this agent's protected workspace."
                    .to_string(),
            );
        }
    }
    Ok(expected)
}

fn new_pairing_code() -> String {
    uuid::Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(8)
        .collect::<String>()
        .to_ascii_uppercase()
}

fn runner_is_current(
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    runner_stop: &Arc<AtomicBool>,
) -> bool {
    !runner_stop.load(Ordering::SeqCst)
        && runtime
            .running
            .lock()
            .ok()
            .and_then(|running| running.get(agent_id).cloned())
            .is_some_and(|current| Arc::ptr_eq(&current, runner_stop))
}

fn update_owner_claim(
    app: &AppHandle,
    runtime: &ChannelAgentRuntime,
    runner_stop: &Arc<AtomicBool>,
    expected_config: &SavedTelegramAgent,
    chat_id: i64,
) -> bool {
    let state = app.state::<AppState>();
    let Ok(operation_gate) = coding_agent_operation_gate(runtime, &expected_config.id) else {
        return false;
    };
    let Ok(_operation_guard) = operation_gate.lock() else {
        return false;
    };
    if !runner_is_current(runtime, &expected_config.id, runner_stop) {
        return false;
    }
    update_saved_agents(&state, |agents| {
        let agent = agents
            .iter_mut()
            .find(|agent| agent.id == expected_config.id && agent.enabled)
            .ok_or_else(|| "The Telegram agent is no longer active.".to_string())?;
        if agent != expected_config {
            return Err("The Telegram agent configuration changed.".to_string());
        }
        agent.owner_chat_id = Some(chat_id);
        agent.pairing_code = None;
        Ok(())
    })
    .is_ok()
}

fn disable_saved_agent_for_invalid_token(app: &AppHandle, config: &SavedTelegramAgent) {
    let state = app.state::<AppState>();
    let _ = update_saved_agents(&state, |agents| {
        if let Some(agent) = agents
            .iter_mut()
            .find(|agent| agent.id == config.id && agent.bot_token == config.bot_token)
        {
            agent.enabled = false;
        }
        Ok(())
    });
}

fn emit_status(app: &AppHandle, agent_id: &str, running: bool, message: impl Into<String>) {
    let _ = app.emit(
        "channel-agent-status",
        ChannelAgentStatusEvent {
            agent_id: agent_id.to_string(),
            running,
            message: message.into(),
        },
    );
}

fn set_runtime_status(runtime: &ChannelAgentRuntime, agent_id: &str, message: impl Into<String>) {
    if let Ok(mut statuses) = runtime.status_messages.lock() {
        statuses.insert(agent_id.to_string(), message.into());
    }
}

fn emit_activity(app: &AppHandle, agent_id: &str, kind: &str, message: impl Into<String>) {
    let _ = app.emit(
        "channel-agent-activity",
        ChannelAgentActivityEvent {
            agent_id: agent_id.to_string(),
            kind: kind.to_string(),
            message: message.into(),
            timestamp: unix_timestamp(),
        },
    );
}

fn chunk_telegram_text(text: &str) -> Vec<String> {
    let mut chunk = String::new();
    let mut chunk_chars = 0usize;
    let mut chunks = Vec::new();
    for ch in text.chars() {
        chunk.push(ch);
        chunk_chars += 1;
        if chunk_chars >= 3_800 {
            chunks.push(std::mem::take(&mut chunk));
            chunk_chars = 0;
        }
    }
    if !chunk.is_empty() {
        chunks.push(chunk);
    }
    if chunks.is_empty() {
        chunks.push("I couldn't create a reply. Please try that again.".to_string());
    }
    chunks
}

fn send_telegram_text(
    client: &Client,
    token: &str,
    chat_id: i64,
    text: &str,
) -> Result<(), String> {
    send_or_edit_telegram_text(client, token, chat_id, None, text)
}

/// Sends `text`, editing `placeholder_message_id` in place for the first
/// chunk when one is given (the expressive-style "reading/thinking" message
/// becoming the real answer) instead of posting a brand-new message. Any
/// overflow past Telegram's length limit still goes out as additional fresh
/// messages, same as the plain send path. Falls back to a fresh send if the
/// edit itself fails (message deleted, etc.) so the reply still reaches the
/// person.
fn send_or_edit_telegram_text(
    client: &Client,
    token: &str,
    chat_id: i64,
    placeholder_message_id: Option<i64>,
    text: &str,
) -> Result<(), String> {
    let mut chunks = chunk_telegram_text(text).into_iter();
    if let Some(message_id) = placeholder_message_id {
        let first = chunks
            .next()
            .expect("chunk_telegram_text never returns empty");
        if edit_telegram_text(client, token, chat_id, message_id, &first).is_err() {
            let _: Value = telegram_call(
                client,
                token,
                "sendMessage",
                &[("chat_id", chat_id.to_string()), ("text", first)],
            )?;
        }
    }
    for part in chunks {
        let _: Value = telegram_call(
            client,
            token,
            "sendMessage",
            &[("chat_id", chat_id.to_string()), ("text", part)],
        )?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct TelegramSentMessage {
    message_id: i64,
}

fn send_telegram_placeholder(
    client: &Client,
    token: &str,
    chat_id: i64,
    text: &str,
) -> Result<i64, String> {
    let sent: TelegramSentMessage = telegram_call(
        client,
        token,
        "sendMessage",
        &[("chat_id", chat_id.to_string()), ("text", text.to_string())],
    )?;
    Ok(sent.message_id)
}

fn edit_telegram_text(
    client: &Client,
    token: &str,
    chat_id: i64,
    message_id: i64,
    text: &str,
) -> Result<(), String> {
    let _: Value = telegram_call(
        client,
        token,
        "editMessageText",
        &[
            ("chat_id", chat_id.to_string()),
            ("message_id", message_id.to_string()),
            ("text", text.to_string()),
        ],
    )?;
    Ok(())
}

fn compact_telegram_line(value: &str, max_chars: usize) -> String {
    let compact = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() <= max_chars {
        return compact;
    }
    let mut bounded = compact
        .chars()
        .take(max_chars.saturating_sub(3))
        .collect::<String>();
    bounded.push_str("...");
    bounded
}

fn replace_ascii_case_insensitive(value: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return value.to_string();
    }
    let haystack = value.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    let mut result = String::with_capacity(value.len());
    let mut cursor = 0usize;
    while let Some(relative) = haystack[cursor..].find(&needle) {
        let start = cursor + relative;
        result.push_str(&value[cursor..start]);
        result.push_str(replacement);
        cursor = start + needle.len();
    }
    result.push_str(&value[cursor..]);
    result
}

fn redact_coding_workspace(value: &str, workspace_path: &str) -> String {
    const REDACTION: &str = "the dedicated coding-agent desktop";
    let workspace = workspace_path.trim().trim_end_matches(['/', '\\']);
    if workspace.is_empty() {
        return value.to_string();
    }
    let mut variants = vec![
        workspace.to_string(),
        workspace.replace('\\', "/"),
        workspace.replace('/', "\\"),
    ];
    variants.extend(
        variants
            .clone()
            .into_iter()
            .map(|path| format!(r"\\?\{path}")),
    );
    variants.sort_by_key(|path| std::cmp::Reverse(path.len()));
    variants.dedup();
    variants.into_iter().fold(value.to_string(), |safe, path| {
        replace_ascii_case_insensitive(&safe, &path, REDACTION)
    })
}

fn telegram_project_file_label(value: &str) -> String {
    let normalized = value.trim().replace('\\', "/");
    let appears_absolute = normalized.starts_with('/')
        || normalized
            .as_bytes()
            .get(1)
            .is_some_and(|character| *character == b':');
    let visible = if appears_absolute {
        normalized.rsplit('/').next().unwrap_or(&normalized)
    } else {
        normalized.trim_start_matches("./")
    };
    let visible = compact_telegram_line(visible, 160);
    if visible.is_empty() {
        "None yet".to_string()
    } else {
        visible
    }
}

fn telegram_coding_phase_label(phase: &str) -> &str {
    match phase {
        "queued" => "Waiting",
        "starting" => "Starting",
        "planning" => "Planning",
        "planned" => "Plan ready",
        "writing" => "Writing",
        "verification" => "Verifying",
        "verification-skipped" => "Verification skipped",
        "repairing" => "Repairing",
        "stopping" => "Stopping safely",
        "completed" => "Completed",
        "unverified" => "Saved, not verified",
        "stopped" => "Stopped",
        "error" => "Error",
        _ => "Working",
    }
}

fn telegram_coding_state_label(session: &CodingAgentSessionSnapshot) -> String {
    match session.runtime_state {
        CodingAgentRuntimeState::Waiting => format!(
            "Waiting in the shared queue (position {})",
            session.queue_position.max(1)
        ),
        CodingAgentRuntimeState::Working => "Working".to_string(),
        CodingAgentRuntimeState::Stopping => "Stopping safely".to_string(),
        CodingAgentRuntimeState::Completed => "Completed".to_string(),
        CodingAgentRuntimeState::Unverified => "Saved, not verified".to_string(),
        CodingAgentRuntimeState::Error => "Error".to_string(),
        CodingAgentRuntimeState::Stopped => "Stopped".to_string(),
    }
}

fn telegram_coding_detail(session: &CodingAgentSessionSnapshot) -> String {
    match session.runtime_state {
        CodingAgentRuntimeState::Waiting => {
            "The task will start automatically when the local worker is free.".to_string()
        }
        CodingAgentRuntimeState::Stopping => {
            "Stopping the active step safely; completed atomic project passes stay intact."
                .to_string()
        }
        CodingAgentRuntimeState::Completed => format!(
            "Finished with {} changed {}.",
            session.files_changed.len(),
            if session.files_changed.len() == 1 {
                "file"
            } else {
                "files"
            }
        ),
        CodingAgentRuntimeState::Unverified => format!(
            "Saved {} changed {}, but did not execute project-controlled verification commands.",
            session.files_changed.len(),
            if session.files_changed.len() == 1 {
                "file"
            } else {
                "files"
            }
        ),
        CodingAgentRuntimeState::Error => {
            let safe_message = redact_coding_workspace(&session.message, &session.workspace_path);
            compact_telegram_line(&safe_message, 300)
        }
        CodingAgentRuntimeState::Stopped => {
            "The task stopped safely; any completed atomic project pass remains available."
                .to_string()
        }
        CodingAgentRuntimeState::Working => match session.phase.as_str() {
            "planning" => "Planning the files and implementation.".to_string(),
            "planned" => "The project plan is ready; file generation is next.".to_string(),
            "writing" => session
                .current_file
                .as_deref()
                .map(telegram_project_file_label)
                .map(|file| format!("Generating {file}."))
                .unwrap_or_else(|| "Generating the project files.".to_string()),
            "verification" => session
                .verification_checks
                .last()
                .map(|check| format!("Running the allowlisted {} verification task.", check.task))
                .unwrap_or_else(|| "Preparing automatic project verification.".to_string()),
            "verification-skipped" => {
                "No safe automatic verification task is available for this project.".to_string()
            }
            "repairing" => format!(
                "Repairing the saved project after verification failed (attempt {} of {}).",
                session.repair_attempt.max(1),
                session.max_repair_attempts.max(1)
            ),
            _ => "Preparing the coding runtime and project context.".to_string(),
        },
    }
}

fn telegram_verification_label(session: &CodingAgentSessionSnapshot) -> String {
    if session.phase == "verification-skipped" {
        return "Skipped safely".to_string();
    }
    let Some(check) = session.verification_checks.last() else {
        return "Not started".to_string();
    };
    let state = match check.state.as_str() {
        "running" => "running",
        "passed" => "passed",
        "failed" => "failed",
        "stopped" => "stopped",
        "timed_out" => "timed out",
        _ => "updated",
    };
    format!(
        "{}/{} · {} · {state}",
        check.cycle, check.max_cycles, check.task
    )
}

fn format_telegram_coding_snapshot(
    heading: &str,
    session: &CodingAgentSessionSnapshot,
    now_ms: u64,
) -> String {
    let current_file = session
        .current_file
        .as_deref()
        .map(telegram_project_file_label)
        .unwrap_or_else(|| "None yet".to_string());
    let start_ms = session.started_at_ms.unwrap_or(session.queued_at_ms);
    let end_ms = if session.runtime_state.is_active() {
        now_ms
    } else {
        session.updated_at_ms
    };
    let elapsed_seconds = end_ms.saturating_sub(start_ms) / 1_000;
    format!(
        "{heading}\n\
         Status: {}\n\
         Phase: {}\n\
         Current file: {current_file}\n\
         Files: {}/{} completed\n\
         Current output: {} characters\n\
         Verification: {}\n\
         Desktop: Dedicated coding-agent desktop\n\
         Elapsed: {elapsed_seconds}s\n\
         Detail: {}",
        telegram_coding_state_label(session),
        telegram_coding_phase_label(&session.phase),
        session.completed_files,
        session.total_files,
        session.output_chars,
        telegram_verification_label(session),
        telegram_coding_detail(session),
    )
}

fn format_telegram_coding_progress(session: &CodingAgentSessionSnapshot, now_ms: u64) -> String {
    format_telegram_coding_snapshot("Coding agent live progress", session, now_ms)
}

fn format_telegram_coding_status(session: &CodingAgentSessionSnapshot, now_ms: u64) -> String {
    format_telegram_coding_snapshot("Coding agent status", session, now_ms)
}

struct TelegramCodingProgressTicker {
    finish_tx: mpsc::Sender<String>,
    handle: std::thread::JoinHandle<()>,
}

impl TelegramCodingProgressTicker {
    fn finish(self, final_session: Option<&CodingAgentSessionSnapshot>) {
        let Self { finish_tx, handle } = self;
        if let Some(final_session) = final_session {
            let final_text = format_telegram_coding_progress(final_session, unix_timestamp_ms());
            let _ = finish_tx.send(final_text);
        }
        drop(finish_tx);
        let _ = handle.join();
    }
}

fn start_telegram_coding_progress_ticker(
    token: &str,
    chat_id: i64,
    runtime: ChannelAgentRuntime,
    coordinator: crate::work_queue::WorkCoordinator,
    initial_session: &CodingAgentSessionSnapshot,
    message_id: i64,
) -> Option<TelegramCodingProgressTicker> {
    // The main bot client has a long-poll timeout. Progress uses its own
    // short request client so a failed edit cannot hold up the final reply
    // for the full getUpdates window.
    let client = telegram_client(false).ok()?;
    let (finish_tx, finish_rx) = mpsc::channel::<String>();
    let token = token.to_string();
    let agent_id = initial_session.agent_id.clone();
    let job_id = initial_session.job_id.clone();
    let handle = std::thread::spawn(move || loop {
        match finish_rx.recv_timeout(TELEGRAM_CODING_PROGRESS_INTERVAL) {
            Ok(final_text) => {
                let _ = edit_telegram_text(&client, &token, chat_id, message_id, &final_text);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {
                let Some(session) = runtime.coding_session_with_live_queue(&agent_id, &coordinator)
                else {
                    break;
                };
                if session.job_id != job_id {
                    break;
                }
                let text = format_telegram_coding_progress(&session, unix_timestamp_ms());
                let _ = edit_telegram_text(&client, &token, chat_id, message_id, &text);
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    });
    Some(TelegramCodingProgressTicker { finish_tx, handle })
}

/// Cycled into the placeholder message while an expressive-style agent is
/// generating, each with an animated 1-3 dot tail (see `run_expressive_ticker`)
/// so it reads like ongoing progress rather than a stuck message. Loops back
/// to the start if generation runs long — local CPU inference can take a
/// while, and "still thinking" beats going silent.
const EXPRESSIVE_STAGES: &[&str] = &[
    "📖 Reading your message",
    "🧠 Thinking",
    "✍️ Writing a reply",
];

/// Runs on its own thread for the lifetime of one generation call, editing
/// the placeholder message on a timer until `stop` is set. Spawned as a
/// separate thread (not async) because `generate_channel_agent_reply` is a
/// blocking call that holds the model lock on the caller's thread — this is
/// the only way to keep the message animating while that call blocks.
fn run_expressive_ticker(
    client: Client,
    token: String,
    chat_id: i64,
    message_id: i64,
    stop: Arc<AtomicBool>,
) {
    let mut tick = 0usize;
    while !stop.load(Ordering::Relaxed) {
        let stage = EXPRESSIVE_STAGES[(tick / 3) % EXPRESSIVE_STAGES.len()];
        let dots = ".".repeat((tick % 3) + 1);
        let _ = edit_telegram_text(
            &client,
            &token,
            chat_id,
            message_id,
            &format!("{stage}{dots}"),
        );
        tick += 1;
        std::thread::sleep(Duration::from_millis(1_100));
    }
}

fn send_typing(client: &Client, token: &str, chat_id: i64) {
    let _ = telegram_call::<Value>(
        client,
        token,
        "sendChatAction",
        &[
            ("chat_id", chat_id.to_string()),
            ("action", "typing".to_string()),
        ],
    );
}

fn compact_history(history: &VecDeque<(String, String)>) -> String {
    history
        .iter()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|(user, assistant)| format!("User: {user}\nAssistant: {assistant}"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn remove_runtime_entry(
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    stop: &Arc<AtomicBool>,
) -> bool {
    let Ok(mut running) = runtime.running.lock() else {
        return false;
    };
    let should_remove = running
        .get(agent_id)
        .map(|current| Arc::ptr_eq(current, stop))
        .unwrap_or(false);
    if should_remove {
        running.remove(agent_id);
    }
    should_remove
}

fn emit_current_runner_status(
    app: &AppHandle,
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    stop: &Arc<AtomicBool>,
    message: impl Into<String>,
) -> bool {
    let Ok(operation_gate) = coding_agent_operation_gate(runtime, agent_id) else {
        return false;
    };
    let Ok(_operation_guard) = operation_gate.lock() else {
        return false;
    };
    if !runner_is_current(runtime, agent_id, stop) {
        return false;
    }
    let message = message.into();
    set_runtime_status(runtime, agent_id, message.clone());
    emit_status(app, agent_id, true, message);
    true
}

fn remove_current_runner_with_status(
    app: &AppHandle,
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    stop: &Arc<AtomicBool>,
    message: impl Into<String>,
) -> bool {
    let Ok(operation_gate) = coding_agent_operation_gate(runtime, agent_id) else {
        return false;
    };
    let Ok(_operation_guard) = operation_gate.lock() else {
        return false;
    };
    if !remove_runtime_entry(runtime, agent_id, stop) {
        return false;
    }
    let message = message.into();
    set_runtime_status(runtime, agent_id, message.clone());
    emit_status(app, agent_id, false, message);
    true
}

fn register_coding_job(
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    ticket_id: &str,
    stop: Arc<AtomicBool>,
) {
    if let Ok(mut jobs) = runtime.coding_jobs.lock() {
        jobs.entry(agent_id.to_string())
            .or_default()
            .push(CodingJobHandle {
                ticket_id: ticket_id.to_string(),
                stop,
            });
    }
}

fn remove_coding_job(runtime: &ChannelAgentRuntime, agent_id: &str, ticket_id: &str) {
    if let Ok(mut jobs) = runtime.coding_jobs.lock() {
        if let Some(agent_jobs) = jobs.get_mut(agent_id) {
            agent_jobs.retain(|job| job.ticket_id != ticket_id);
            if agent_jobs.is_empty() {
                jobs.remove(agent_id);
            }
        }
    }
}

fn request_coding_jobs_stop(runtime: &ChannelAgentRuntime, agent_id: &str) -> usize {
    let handles = runtime
        .coding_jobs
        .lock()
        .ok()
        .and_then(|jobs| jobs.get(agent_id).cloned())
        .unwrap_or_default();
    for handle in &handles {
        handle.stop.store(true, Ordering::SeqCst);
    }
    handles.len()
}

struct CodingRestoreRegistration {
    runtime: ChannelAgentRuntime,
    agent_id: String,
    ticket_id: String,
}

impl Drop for CodingRestoreRegistration {
    fn drop(&mut self) {
        if let Ok(mut reservations) = self.runtime.coding_restores.lock() {
            let matches_this_restore = reservations
                .get(&self.agent_id)
                .is_some_and(|reservation| reservation.ticket_id == self.ticket_id);
            if matches_this_restore {
                reservations.remove(&self.agent_id);
            }
        }
    }
}

fn reserve_coding_restore(
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    ticket_id: &str,
    cancellation: Arc<AtomicBool>,
) -> Result<CodingRestoreRegistration, String> {
    let mut reservations = runtime
        .coding_restores
        .lock()
        .map_err(|_| "Coding-agent restore state is unavailable.".to_string())?;
    if reservations.contains_key(agent_id) {
        return Err(
            "A checkpoint restore for this coding agent is already queued or working.".to_string(),
        );
    }
    reservations.insert(
        agent_id.to_string(),
        CodingRestoreReservation {
            ticket_id: ticket_id.to_string(),
            cancellation,
            working: false,
        },
    );
    Ok(CodingRestoreRegistration {
        runtime: runtime.clone(),
        agent_id: agent_id.to_string(),
        ticket_id: ticket_id.to_string(),
    })
}

fn mark_coding_restore_working(
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    ticket_id: &str,
) -> Result<(), String> {
    let mut reservations = runtime
        .coding_restores
        .lock()
        .map_err(|_| "Coding-agent restore state is unavailable.".to_string())?;
    let reservation = reservations
        .get_mut(agent_id)
        .filter(|reservation| reservation.ticket_id == ticket_id)
        .ok_or_else(|| "The checkpoint restore reservation is no longer available.".to_string())?;
    if reservation.cancellation.load(Ordering::SeqCst) {
        return Err("The checkpoint restore was cancelled while waiting.".to_string());
    }
    reservation.working = true;
    Ok(())
}

enum CancelRestoreOutcome {
    None,
    Cancelled,
    Working,
}

fn cancel_queued_coding_restore(
    app: &AppHandle,
    runtime: &ChannelAgentRuntime,
    coordinator: &crate::work_queue::WorkCoordinator,
    agent_id: &str,
) -> Result<CancelRestoreOutcome, String> {
    let ticket_id = {
        let reservations = runtime
            .coding_restores
            .lock()
            .map_err(|_| "Coding-agent restore state is unavailable.".to_string())?;
        let Some(reservation) = reservations.get(agent_id) else {
            return Ok(CancelRestoreOutcome::None);
        };
        if reservation.working {
            return Ok(CancelRestoreOutcome::Working);
        }
        reservation.cancellation.store(true, Ordering::SeqCst);
        reservation.ticket_id.clone()
    };
    let _ = crate::work_queue::cancel_with_event(app, coordinator, &ticket_id);
    Ok(CancelRestoreOutcome::Cancelled)
}

struct CodingJobRegistration {
    runtime: ChannelAgentRuntime,
    agent_id: String,
    ticket_id: String,
}

impl Drop for CodingJobRegistration {
    fn drop(&mut self) {
        remove_coding_job(&self.runtime, &self.agent_id, &self.ticket_id);
    }
}

struct WorkCompletion {
    app: AppHandle,
    coordinator: crate::work_queue::WorkCoordinator,
    ticket_id: String,
}

impl Drop for WorkCompletion {
    fn drop(&mut self) {
        let _ =
            crate::work_queue::complete_with_event(&self.app, &self.coordinator, &self.ticket_id);
    }
}

fn coding_agent_result_state(
    result: &crate::pro_code::ProjectGenerationResult,
) -> CodingAgentRuntimeState {
    match result.verification.as_ref().map(|summary| summary.state) {
        Some(crate::pro_code::ProjectVerificationState::Failed) => CodingAgentRuntimeState::Error,
        Some(crate::pro_code::ProjectVerificationState::Stopped) => {
            CodingAgentRuntimeState::Stopped
        }
        Some(crate::pro_code::ProjectVerificationState::Passed) => {
            CodingAgentRuntimeState::Completed
        }
        Some(crate::pro_code::ProjectVerificationState::Skipped) | None => {
            CodingAgentRuntimeState::Unverified
        }
    }
}

fn coding_agent_verification_text(result: &crate::pro_code::ProjectGenerationResult) -> String {
    let Some(summary) = result.verification.as_ref() else {
        return "Automatic verification was not run.".to_string();
    };
    match summary.state {
        crate::pro_code::ProjectVerificationState::Passed => format!(
            "Verification passed in cycle {} after {} repair {}. {}",
            summary.cycles,
            summary.repairs,
            if summary.repairs == 1 {
                "attempt"
            } else {
                "attempts"
            },
            summary.message
        ),
        crate::pro_code::ProjectVerificationState::Skipped => {
            // Checks need Docker, which almost nobody has. Saying that in three
            // sentences of machine talk made a successful first build read as a
            // failure (2026-09-20).
            if summary.message.contains("isolated verification is disabled")
                || summary.message.to_lowercase().contains("docker")
            {
                "The files were saved. Automatic checks need Docker, which isn't set up here."
                    .to_string()
            } else {
                format!("Verification skipped safely. {}", summary.message)
            }
        }
        crate::pro_code::ProjectVerificationState::Failed => format!(
            "Verification needs attention after {} cycles and {} repair attempts{}: {}",
            summary.cycles,
            summary.repairs,
            summary
                .task
                .as_deref()
                .map(|task| format!(" (last task: {task})"))
                .unwrap_or_default(),
            summary.message
        ),
        crate::pro_code::ProjectVerificationState::Stopped => format!(
            "Verification stopped after {} cycles and {} repair attempts{}: {}",
            summary.cycles,
            summary.repairs,
            summary
                .task
                .as_deref()
                .map(|task| format!(" (active task: {task})"))
                .unwrap_or_default(),
            summary.message
        ),
    }
}

fn coding_agent_activity_kind(state: CodingAgentRuntimeState) -> &'static str {
    match state {
        CodingAgentRuntimeState::Completed => "completed",
        CodingAgentRuntimeState::Unverified => "unverified",
        CodingAgentRuntimeState::Stopped => "stopped",
        CodingAgentRuntimeState::Error => "error",
        _ => "working",
    }
}

fn save_coding_recovery_checkpoint(
    app: &AppHandle,
    runtime: &ChannelAgentRuntime,
    config: &SavedTelegramAgent,
    ticket_id: &str,
    label: &str,
) -> Result<(), String> {
    crate::code_checkpoints::create_code_checkpoint(&config.workspace_path, Some(label))?;
    runtime.update_coding_session(app, &config.id, ticket_id, |session| {
        push_coding_activity(
            session,
            "checkpoint",
            format!("Saved recovery point: {label}"),
        );
    });
    Ok(())
}

/// Git and Docker are not installed on most people's PCs, and neither is
/// something a person asked for. A missing one used to end every build with a
/// paragraph of machine talk -- "No pre-task recovery checkpoint was available:
/// Git executable was not found in an absolute PATH directory" -- which reads
/// as a failure when the project was built and saved perfectly (2026-09-20, a
/// real user's first ever build). Keep it to one short line they can act on, or
/// nothing at all.
fn tidy_checkpoint_warnings(warnings: &[String]) -> Option<String> {
    let missing_git = warnings
        .iter()
        .any(|warning| warning.contains("Git executable was not found"));
    let others: Vec<&String> = warnings
        .iter()
        .filter(|warning| !warning.contains("Git executable was not found"))
        .collect();
    let mut lines = Vec::new();
    if missing_git {
        lines.push(
            "Install Git if you want undo points for AI edits — everything else worked."
                .to_string(),
        );
    }
    for warning in others {
        lines.push(warning.to_string());
    }
    (!lines.is_empty()).then(|| lines.join(" "))
}

fn note_coding_checkpoint_warning(
    app: &AppHandle,
    runtime: &ChannelAgentRuntime,
    agent_id: &str,
    ticket_id: &str,
    message: &str,
) {
    runtime.update_coding_session(app, agent_id, ticket_id, |session| {
        push_coding_activity(session, "warning", message);
    });
}

fn enqueue_coding_job(
    app: AppHandle,
    client: Client,
    config: SavedTelegramAgent,
    runtime: ChannelAgentRuntime,
    runner_stop: Arc<AtomicBool>,
    chat_id: i64,
    sender: String,
    request: String,
    update_id: i64,
) {
    if runtime.has_active_coding_session(&config.id) {
        let _ = send_telegram_text(
            &client,
            &config.bot_token,
            chat_id,
            "This coding agent already has a queued or working task. Send /status to check it or /stop to stop it safely.",
        );
        return;
    }
    // Create the progress message before joining the shared work queue. A
    // slow Telegram request can delay acknowledgement, but it cannot leave
    // the queue's first ticket idle while holding up every local worker.
    let progress_message_id = telegram_client(false).ok().and_then(|progress_client| {
        send_telegram_placeholder(
            &progress_client,
            &config.bot_token,
            chat_id,
            "Coding agent\nStatus: Preparing the project request",
        )
        .ok()
    });
    let operation_gate = match coding_agent_operation_gate(&runtime, &config.id) {
        Ok(gate) => gate,
        Err(error) => {
            if let Some(message_id) = progress_message_id {
                let _ = edit_telegram_text(&client, &config.bot_token, chat_id, message_id, &error);
            } else {
                let _ = send_telegram_text(&client, &config.bot_token, chat_id, &error);
            }
            return;
        }
    };
    let operation_guard = match operation_gate.lock() {
        Ok(guard) => guard,
        Err(_) => {
            let message = "Coding-agent lifecycle state is unavailable. Try again.";
            if let Some(message_id) = progress_message_id {
                let _ =
                    edit_telegram_text(&client, &config.bot_token, chat_id, message_id, message);
            } else {
                let _ = send_telegram_text(&client, &config.bot_token, chat_id, message);
            }
            return;
        }
    };
    let agent_is_live = runner_is_current(&runtime, &config.id, &runner_stop) && {
        let state = app.state::<AppState>();
        load_saved_agents(&state).ok().is_some_and(|agents| {
            agents
                .into_iter()
                .any(|agent| agent.enabled && agent == config)
        })
    };
    if !agent_is_live || runtime.has_active_coding_session(&config.id) {
        drop(operation_guard);
        let message = if agent_is_live {
            "This coding agent already has a queued or working task. Send /status to check it or /stop to stop it safely."
        } else {
            "This coding agent is no longer active in GreenCube. Re-enable it before sending another project request."
        };
        if let Some(message_id) = progress_message_id {
            let _ = edit_telegram_text(&client, &config.bot_token, chat_id, message_id, message);
        } else {
            let _ = send_telegram_text(&client, &config.bot_token, chat_id, message);
        }
        return;
    }
    let coordinator = app.state::<AppState>().work_queue.clone();
    let ticket_id = format!("telegram:{}:{update_id}", config.id);
    let restore_gate = match runtime.coding_restores.lock() {
        Ok(reservations) => {
            if reservations.contains_key(&config.id) {
                drop(reservations);
                let message =
                    "A checkpoint restore for this coding agent is queued or working. Send the project request again after it finishes.";
                if let Some(message_id) = progress_message_id {
                    let _ = edit_telegram_text(
                        &client,
                        &config.bot_token,
                        chat_id,
                        message_id,
                        message,
                    );
                } else {
                    let _ = send_telegram_text(&client, &config.bot_token, chat_id, message);
                }
                return;
            }
            reservations
        }
        Err(_) => {
            let message = "Coding-agent restore state is unavailable. Try again.";
            if let Some(message_id) = progress_message_id {
                let _ =
                    edit_telegram_text(&client, &config.bot_token, chat_id, message_id, message);
            } else {
                let _ = send_telegram_text(&client, &config.bot_token, chat_id, message);
            }
            return;
        }
    };
    let snapshot = match crate::work_queue::enqueue_with_event(
        &app,
        &coordinator,
        ticket_id.clone(),
        "code",
        config.id.clone(),
        config.name.clone(),
        format!("Telegram project request from {sender}"),
    ) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            // getUpdates can occasionally replay an update after reconnecting.
            // The deterministic ticket keeps that replay idempotent.
            if !error.contains("already queued") {
                let _ = send_telegram_text(
                    &client,
                    &config.bot_token,
                    chat_id,
                    &format!("I couldn't queue that coding task: {error}"),
                );
            }
            return;
        }
    };
    let queue_position = snapshot
        .items
        .iter()
        .find(|item| item.id == ticket_id)
        .map(|item| item.queue_position)
        .unwrap_or(1);
    let session_state = if queue_position == 1 {
        CodingAgentRuntimeState::Working
    } else {
        CodingAgentRuntimeState::Waiting
    };
    let cancellation = Arc::new(AtomicBool::new(false));
    register_coding_job(&runtime, &config.id, &ticket_id, cancellation.clone());
    let initial_session = match runtime.begin_coding_session(
        &app,
        &config.id,
        &ticket_id,
        "telegram",
        &request,
        &config.workspace_path,
        session_state,
        queue_position,
    ) {
        Ok(session) => session,
        Err(error) => {
            remove_coding_job(&runtime, &config.id, &ticket_id);
            let _ = crate::work_queue::cancel_with_event(&app, &coordinator, &ticket_id);
            let _ = send_telegram_text(&client, &config.bot_token, chat_id, &error);
            return;
        }
    };
    drop(restore_gate);
    drop(operation_guard);
    let initial = if queue_position == 1 {
        "I’m starting this project now. I’ll keep listening while the coding work runs.".to_string()
    } else {
        format!(
            "Queued at position {queue_position}. One local worker runs agents, automations, and coding in order; I’ll start automatically."
        )
    };
    let progress_ticker = progress_message_id.and_then(|message_id| {
        start_telegram_coding_progress_ticker(
            &config.bot_token,
            chat_id,
            runtime.clone(),
            coordinator.clone(),
            &initial_session,
            message_id,
        )
    });
    if progress_ticker.is_none() {
        let token = config.bot_token.clone();
        let initial_for_send = initial.clone();
        std::thread::spawn(move || {
            if let Ok(progress_client) = telegram_client(false) {
                let _ = send_telegram_text(&progress_client, &token, chat_id, &initial_for_send);
            }
        });
    }
    emit_activity(
        &app,
        &config.id,
        if queue_position == 1 {
            "working"
        } else {
            "waiting"
        },
        initial,
    );

    std::thread::spawn(move || {
        let registration = CodingJobRegistration {
            runtime: runtime.clone(),
            agent_id: config.id.clone(),
            ticket_id: ticket_id.clone(),
        };
        let acquired = coordinator.wait_for_turn(&ticket_id, Some(cancellation.as_ref()));
        if !matches!(
            acquired,
            Ok(crate::work_queue::WaitForTurnOutcome::Acquired)
        ) {
            let final_session = runtime.finish_coding_session(
                &app,
                &config.id,
                &ticket_id,
                CodingAgentRuntimeState::Stopped,
                Vec::new(),
                "The queued coding task was stopped safely.".to_string(),
            );
            drop(registration);
            crate::work_queue::emit_snapshot(&app, &coordinator);
            if let Some(ticker) = progress_ticker {
                ticker.finish(final_session.as_ref());
            }
            let _ = send_telegram_text(
                &client,
                &config.bot_token,
                chat_id,
                "The queued coding task was stopped.",
            );
            return;
        }
        let completion = WorkCompletion {
            app: app.clone(),
            coordinator: coordinator.clone(),
            ticket_id: ticket_id.clone(),
        };
        runtime.mark_coding_session_working(&app, &config.id, &ticket_id);
        emit_activity(&app, &config.id, "working", "Coding project is running");

        let task_prompt = if config.instructions.trim().is_empty() {
            request.clone()
        } else {
            format!(
                "Standing instructions for this coding agent:\n{}\n\nTelegram request:\n{}",
                config.instructions.trim(),
                request
            )
        };
        let observer = |progress| {
            runtime.apply_project_progress(&app, &config.id, &ticket_id, progress);
        };
        let mut checkpoint_warnings = Vec::new();
        if let Err(error) = save_coding_recovery_checkpoint(
            &app,
            &runtime,
            &config,
            &ticket_id,
            "Before Telegram task",
        ) {
            checkpoint_warnings.push(format!(
                "No pre-task recovery checkpoint was available: {error}"
            ));
        }
        let result = crate::pro_code::run_coding_agent_project(
            &app,
            &task_prompt,
            &config.workspace_path,
            config.allow_project_commands,
            None,
            crate::code_review::BuildMode::Auto,
            &cancellation,
            Some(&observer),
        );
        if result.is_ok() {
            if let Err(error) = save_coding_recovery_checkpoint(
                &app,
                &runtime,
                &config,
                &ticket_id,
                "After Telegram task",
            ) {
                checkpoint_warnings.push(format!(
                    "The project was saved, but the final recovery checkpoint failed: {error}"
                ));
            }
        }
        for warning in &checkpoint_warnings {
            note_coding_checkpoint_warning(&app, &runtime, &config.id, &ticket_id, warning);
        }
        match result {
            Ok(result) => {
                let final_state = coding_agent_result_state(&result);
                let verification = coding_agent_verification_text(&result);
                let files = result.files_changed.join(", ");
                let heading = match final_state {
                    CodingAgentRuntimeState::Completed => "Finished the project task.",
                    CodingAgentRuntimeState::Unverified => {
                        "Saved the project task without isolated verification."
                    }
                    CodingAgentRuntimeState::Stopped => {
                        "Stopped safely after saving the last complete project pass."
                    }
                    CodingAgentRuntimeState::Error => {
                        "Saved the project changes, but verification still needs attention."
                    }
                    _ => "Finished the project task.",
                };
                let mut reply = format!(
                    "{heading}\n\n{verification}\n\nFiles changed ({}): {}\n\nWorkspace: dedicated coding-agent desktop\n\nOpen Workbench → Code to inspect and edit it.",
                    result.files_changed.len(),
                    if files.is_empty() { "(none)" } else { &files }
                );
                if let Some(warning) = tidy_checkpoint_warnings(&checkpoint_warnings) {
                    reply.push_str("\n\n");
                    reply.push_str(&warning);
                }
                // Git diagnostics can include the absolute workspace path, so
                // redact only after every recovery warning has been appended.
                let reply = redact_coding_workspace(&reply, &config.workspace_path);
                let final_session = runtime.finish_coding_session(
                    &app,
                    &config.id,
                    &ticket_id,
                    final_state,
                    result.files_changed,
                    reply.clone(),
                );
                // Commit terminal state and deregister the former mutator before
                // FIFO promotion. Telegram I/O must not retain the worker slot.
                drop(registration);
                drop(completion);
                if let Some(ticker) = progress_ticker {
                    ticker.finish(final_session.as_ref());
                }
                let _ = send_telegram_text(&client, &config.bot_token, chat_id, &reply);
                emit_activity(
                    &app,
                    &config.id,
                    coding_agent_activity_kind(final_state),
                    reply,
                );
            }
            Err(error) => {
                let stopped = cancellation.load(Ordering::SeqCst);
                let reply = if stopped {
                    "The coding task was stopped safely. No partial project write was committed."
                        .to_string()
                } else if error.starts_with("Nothing was changed") {
                    // Already says it in plain words (the all-or-nothing change): not twice.
                    error.to_string()
                } else {
                    format!(
                        "The coding task stopped safely without a partial project write: {error}"
                    )
                };
                let reply = redact_coding_workspace(&reply, &config.workspace_path);
                let final_session = runtime.finish_coding_session(
                    &app,
                    &config.id,
                    &ticket_id,
                    if stopped {
                        CodingAgentRuntimeState::Stopped
                    } else {
                        CodingAgentRuntimeState::Error
                    },
                    Vec::new(),
                    reply.clone(),
                );
                drop(registration);
                drop(completion);
                if let Some(ticker) = progress_ticker {
                    ticker.finish(final_session.as_ref());
                }
                let _ = send_telegram_text(&client, &config.bot_token, chat_id, &reply);
                emit_activity(
                    &app,
                    &config.id,
                    if stopped { "stopped" } else { "error" },
                    reply,
                );
            }
        }
    });
}

fn spawn_local_coding_job(
    app: AppHandle,
    config: SavedTelegramAgent,
    runtime: ChannelAgentRuntime,
    coordinator: crate::work_queue::WorkCoordinator,
    ticket_id: String,
    request: String,
    reference_context: Option<String>,
    model_id: Option<String>,
    build_mode: crate::code_review::BuildMode,
    cancellation: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let registration = CodingJobRegistration {
            runtime: runtime.clone(),
            agent_id: config.id.clone(),
            ticket_id: ticket_id.clone(),
        };
        let acquired = coordinator.wait_for_turn(&ticket_id, Some(cancellation.as_ref()));
        if !matches!(
            acquired,
            Ok(crate::work_queue::WaitForTurnOutcome::Acquired)
        ) {
            runtime.finish_coding_session(
                &app,
                &config.id,
                &ticket_id,
                CodingAgentRuntimeState::Stopped,
                Vec::new(),
                "The queued coding task was stopped safely.".to_string(),
            );
            drop(registration);
            crate::work_queue::emit_snapshot(&app, &coordinator);
            return;
        }

        let completion = WorkCompletion {
            app: app.clone(),
            coordinator: coordinator.clone(),
            ticket_id: ticket_id.clone(),
        };
        runtime.mark_coding_session_working(&app, &config.id, &ticket_id);
        emit_activity(
            &app,
            &config.id,
            "working",
            "Code-tab project task is running",
        );

        let request_with_references = if let Some(references) = reference_context.as_deref() {
            format!("{request}\n\n{references}")
        } else {
            request.clone()
        };
        let task_prompt = if config.instructions.trim().is_empty() {
            request_with_references
        } else {
            format!(
                "Standing instructions for this coding agent:\n{}\n\nCode tab request:\n{}",
                config.instructions.trim(),
                request_with_references
            )
        };
        let observer = |progress| {
            runtime.apply_project_progress(&app, &config.id, &ticket_id, progress);
        };
        let mut checkpoint_warnings = Vec::new();
        if let Err(error) = save_coding_recovery_checkpoint(
            &app,
            &runtime,
            &config,
            &ticket_id,
            "Before Code-tab task",
        ) {
            checkpoint_warnings.push(format!(
                "No pre-task recovery checkpoint was available: {error}"
            ));
        }
        let result = crate::pro_code::run_coding_agent_project(
            &app,
            &task_prompt,
            &config.workspace_path,
            config.allow_project_commands,
            model_id.as_deref(),
            build_mode,
            &cancellation,
            Some(&observer),
        );
        if result.is_ok() {
            if let Err(error) = save_coding_recovery_checkpoint(
                &app,
                &runtime,
                &config,
                &ticket_id,
                "After Code-tab task",
            ) {
                checkpoint_warnings.push(format!(
                    "The project was saved, but the final recovery checkpoint failed: {error}"
                ));
            }
        }
        for warning in &checkpoint_warnings {
            note_coding_checkpoint_warning(&app, &runtime, &config.id, &ticket_id, warning);
        }
        match result {
            Ok(result) if build_mode != crate::code_review::BuildMode::Auto => {
                let message = match (&result.pending_review, build_mode) {
                    (_, crate::code_review::BuildMode::Plan) => match &result.plan_explanation {
                        Some(explanation) => format!("{explanation}\n\nNothing was changed yet."),
                        None => format!(
                            "Here is the plan: {} {}. Nothing was changed.",
                            result.plan.len(),
                            if result.plan.len() == 1 { "file" } else { "files" }
                        ),
                    },
                    (Some(review), _) => format!(
                        "{} {} ready. Nothing is saved until you accept.",
                        review.files.len(),
                        if review.files.len() == 1 { "file is" } else { "files are" }
                    ),
                    (None, _) => "Finished without any file changes.".to_string(),
                };
                let message = with_engine_notes(message);
                let pending_review = result.pending_review.clone();
                runtime.update_coding_session(&app, &config.id, &ticket_id, move |session| {
                    session.pending_review = pending_review;
                });
                runtime.finish_coding_session(
                    &app,
                    &config.id,
                    &ticket_id,
                    CodingAgentRuntimeState::Completed,
                    Vec::new(),
                    message.clone(),
                );
                drop(registration);
                drop(completion);
                emit_activity(&app, &config.id, "completed", message);
            }
            Ok(result) => {
                let final_state = coding_agent_result_state(&result);
                let verification = coding_agent_verification_text(&result);
                let count = result.files_changed.len();
                let noun = if count == 1 { "file" } else { "files" };
                // A build that worked says nothing under "Worked 7m · 3 files":
                // every Code-tab answer read "Saved 3 project files in this
                // agent desktop without isolated verification. … need Docker",
                // machine talk in English to a student in any language (robot
                // screenshots, 2026-10-30). Only what the engine said and the
                // Git note are left to show.
                let (activity, headline) = match final_state {
                    CodingAgentRuntimeState::Completed | CodingAgentRuntimeState::Unverified => {
                        (format!("Saved {count} {noun}."), String::new())
                    }
                    CodingAgentRuntimeState::Stopped => {
                        let line = format!(
                            "Stopped safely after saving the last complete project pass ({count} {noun}). {verification}"
                        );
                        (line.clone(), line)
                    }
                    CodingAgentRuntimeState::Error => {
                        let line = format!(
                            "Saved {count} project {noun}, but automatic verification still needs attention. {verification}"
                        );
                        (line.clone(), line)
                    }
                    _ => (format!("Saved {count} {noun}."), String::new()),
                };
                let message = match tidy_checkpoint_warnings(&checkpoint_warnings) {
                    Some(warning) => format!("{headline} {warning}").trim().to_string(),
                    None => headline,
                };
                let message = with_engine_notes(message).trim().to_string();
                runtime.finish_coding_session(
                    &app,
                    &config.id,
                    &ticket_id,
                    final_state,
                    result.files_changed,
                    message.clone(),
                );
                let message = if message.is_empty() { activity } else { message };
                drop(registration);
                drop(completion);
                emit_activity(
                    &app,
                    &config.id,
                    coding_agent_activity_kind(final_state),
                    message,
                );
            }
            Err(error) => {
                let stopped = cancellation.load(Ordering::SeqCst);
                let message = if stopped {
                    "The coding task was stopped safely. No partial project write was committed."
                        .to_string()
                } else if error.starts_with("Nothing was changed") {
                    // Already says it in plain words (the all-or-nothing change): not twice.
                    error.to_string()
                } else {
                    format!(
                        "The coding task stopped safely without a partial project write: {error}"
                    )
                };
                runtime.finish_coding_session(
                    &app,
                    &config.id,
                    &ticket_id,
                    if stopped {
                        CodingAgentRuntimeState::Stopped
                    } else {
                        CodingAgentRuntimeState::Error
                    },
                    Vec::new(),
                    message.clone(),
                );
                drop(registration);
                drop(completion);
                emit_activity(
                    &app,
                    &config.id,
                    if stopped { "stopped" } else { "error" },
                    message,
                );
            }
        }
    });
}

fn run_telegram_loop(
    app: AppHandle,
    mut config: SavedTelegramAgent,
    stop: Arc<AtomicBool>,
    runtime: ChannelAgentRuntime,
) {
    let client = match telegram_client(true) {
        Ok(client) => client,
        Err(error) => {
            remove_current_runner_with_status(&app, &runtime, &config.id, &stop, error);
            return;
        }
    };

    // Long polling and webhooks are mutually exclusive. A user should not have
    // to know that: switching the agent on moves the bot to the local runner.
    let mut setup_errors = 0u32;
    loop {
        if stop.load(Ordering::Relaxed) {
            remove_current_runner_with_status(&app, &runtime, &config.id, &stop, "Agent stopped");
            return;
        }
        match telegram_call::<bool>(
            &client,
            &config.bot_token,
            "deleteWebhook",
            &[("drop_pending_updates", "false".to_string())],
        ) {
            Ok(_) => break,
            Err(error) => {
                setup_errors += 1;
                let lower = error.to_ascii_lowercase();
                if lower.contains("unauthorized") || lower.contains("not found") {
                    disable_saved_agent_for_invalid_token(&app, &config);
                    remove_current_runner_with_status(
                        &app,
                        &runtime,
                        &config.id,
                        &stop,
                        format!("Telegram rejected this bot token: {error}"),
                    );
                    return;
                }
                if setup_errors == 1 || setup_errors % 5 == 0 {
                    emit_current_runner_status(
                        &app,
                        &runtime,
                        &config.id,
                        &stop,
                        format!(
                            "Waiting for Telegram before starting; retrying automatically ({error})"
                        ),
                    );
                }
                std::thread::sleep(Duration::from_secs(setup_errors.min(10) as u64));
            }
        }
    }

    if !emit_current_runner_status(
        &app,
        &runtime,
        &config.id,
        &stop,
        format!("@{} is listening on this PC", config.bot_username),
    ) {
        remove_runtime_entry(&runtime, &config.id, &stop);
        return;
    }

    let mut offset: i64 = 0;
    let mut histories: HashMap<i64, VecDeque<(String, String)>> = HashMap::new();
    let mut pending_actions: HashMap<i64, PendingChannelAction> = HashMap::new();
    let mut consecutive_errors = 0u32;

    while !stop.load(Ordering::Relaxed) {
        let updates = telegram_call::<Vec<Value>>(
            &client,
            &config.bot_token,
            "getUpdates",
            &[
                ("offset", offset.to_string()),
                ("timeout", "25".to_string()),
                ("allowed_updates", "[\"message\"]".to_string()),
            ],
        );

        let updates = match updates {
            Ok(updates) => {
                if consecutive_errors > 0 {
                    emit_current_runner_status(
                        &app,
                        &runtime,
                        &config.id,
                        &stop,
                        format!("@{} reconnected and is listening", config.bot_username),
                    );
                }
                consecutive_errors = 0;
                updates
            }
            Err(error) => {
                consecutive_errors += 1;
                let lower = error.to_ascii_lowercase();
                if lower.contains("unauthorized") || lower.contains("not found") {
                    disable_saved_agent_for_invalid_token(&app, &config);
                    remove_current_runner_with_status(
                        &app,
                        &runtime,
                        &config.id,
                        &stop,
                        "Telegram rejected this bot token. Reconnect the agent with a fresh BotFather token.",
                    );
                    return;
                }
                if lower.contains("conflict") || lower.contains("terminated by other getupdates") {
                    remove_current_runner_with_status(
                        &app,
                        &runtime,
                        &config.id,
                        &stop,
                        format!(
                            "Telegram stopped this agent: {error}. Make sure this bot token is not running in another app."
                        ),
                    );
                    return;
                }
                if consecutive_errors == 1 || consecutive_errors % 5 == 0 {
                    let status = format!(
                        "Telegram is temporarily unreachable; retrying automatically ({error})"
                    );
                    emit_current_runner_status(&app, &runtime, &config.id, &stop, status.clone());
                    emit_activity(&app, &config.id, "warning", status);
                }
                std::thread::sleep(Duration::from_secs(consecutive_errors.min(10) as u64));
                continue;
            }
        };

        for update in updates {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let Some(update_id) = update.get("update_id").and_then(Value::as_i64) else {
                continue;
            };
            offset = offset.max(update_id + 1);
            let Some(message) = update.get("message") else {
                continue;
            };
            let Some(text) = message.get("text").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            let Some(chat_id) = message
                .get("chat")
                .and_then(|chat| chat.get("id"))
                .and_then(Value::as_i64)
            else {
                continue;
            };
            let chat_type = message
                .get("chat")
                .and_then(|chat| chat.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let sender = message
                .get("from")
                .and_then(|from| from.get("first_name"))
                .and_then(Value::as_str)
                .unwrap_or("Telegram user");

            if config.access_mode == "owner" {
                match config.owner_chat_id {
                    None => {
                        if chat_type != "private" {
                            let _ = send_telegram_text(
                                &client,
                                &config.bot_token,
                                chat_id,
                                "Open a private chat with me and press Start to connect this GreenCube agent.",
                            );
                            continue;
                        }
                        if normalized_agent_mode(&config.mode) == "coding" {
                            let expected = config.pairing_code.as_deref().unwrap_or("");
                            let supplied = text.strip_prefix("/pair ").map(str::trim).unwrap_or("");
                            if expected.is_empty() || !supplied.eq_ignore_ascii_case(expected) {
                                let _ = send_telegram_text(
                                    &client,
                                    &config.bot_token,
                                    chat_id,
                                    "This coding agent is locked. In GreenCube, open the agent card and send the exact /pair CODE command shown there.",
                                );
                                continue;
                            }
                        }
                        if !update_owner_claim(&app, &runtime, &stop, &config, chat_id) {
                            let _ = send_telegram_text(
                                &client,
                                &config.bot_token,
                                chat_id,
                                "This agent changed or was turned off in GreenCube before pairing completed. Re-open the current agent and try again.",
                            );
                            continue;
                        }
                        config.owner_chat_id = Some(chat_id);
                        config.pairing_code = None;
                        let welcome = format!(
                            "Connected. I’m {} and I’ll only answer this Telegram account. Send me any task when you’re ready.",
                            config.name
                        );
                        let _ = send_telegram_text(&client, &config.bot_token, chat_id, &welcome);
                        emit_activity(
                            &app,
                            &config.id,
                            "connected",
                            format!("Private owner connected: {sender}"),
                        );
                        emit_current_runner_status(
                            &app,
                            &runtime,
                            &config.id,
                            &stop,
                            if normalized_agent_mode(&config.mode) == "coding" {
                                "Coding agent paired to its owner"
                            } else {
                                "Private owner connected; automation delivery is ready"
                            },
                        );
                        if text == "/start" || text.starts_with("/pair ") {
                            continue;
                        }
                    }
                    Some(owner) if owner != chat_id => {
                        let _ = send_telegram_text(
                            &client,
                            &config.bot_token,
                            chat_id,
                            "This is a private GreenCube agent.",
                        );
                        continue;
                    }
                    Some(_) => {}
                }
            }

            if text == "/start" {
                let welcome = if normalized_agent_mode(&config.mode) == "coding" {
                    format!(
                        "Hi — I’m {}. Send a project request and I’ll work inside my dedicated GreenCube workspace.",
                        config.name
                    )
                } else {
                    format!("Hi — I’m {}. What can I help you with?", config.name)
                };
                let _ = send_telegram_text(&client, &config.bot_token, chat_id, &welcome);
                continue;
            }

            if normalized_agent_mode(&config.mode) == "coding" {
                if text == "/status" {
                    let coordinator = app.state::<AppState>().work_queue.clone();
                    let status = runtime
                        .coding_session_with_live_queue(&config.id, &coordinator)
                        .map(|session| format_telegram_coding_status(&session, unix_timestamp_ms()))
                        .unwrap_or_else(|| {
                            "Coding agent status\n\
                             Status: Inactive and ready\n\
                             Phase: Ready\n\
                             Current file: None yet\n\
                             Files: 0/0 completed\n\
                             Current output: 0 characters\n\
                             Desktop: Dedicated coding-agent desktop\n\
                             Detail: Send a project request to start."
                                .to_string()
                        });
                    let _ = send_telegram_text(&client, &config.bot_token, chat_id, &status);
                    continue;
                }
                if text == "/stop" {
                    let stopped = request_coding_jobs_stop(&runtime, &config.id);
                    let reply = if stopped == 0 {
                        "There is no queued or working coding task to stop.".to_string()
                    } else {
                        format!(
                            "Stopping {stopped} coding {} safely.",
                            if stopped == 1 { "task" } else { "tasks" }
                        )
                    };
                    if stopped > 0 {
                        runtime.mark_coding_session_stopping(&app, &config.id);
                    }
                    let _ = send_telegram_text(&client, &config.bot_token, chat_id, &reply);
                    continue;
                }
                enqueue_coding_job(
                    app.clone(),
                    client.clone(),
                    config.clone(),
                    runtime.clone(),
                    stop.clone(),
                    chat_id,
                    sender.to_string(),
                    text.to_string(),
                    update_id,
                );
                continue;
            }

            // A drafted action from the PREVIOUS turn is waiting on exactly
            // this reply. Confirm-or-drop it here, before generating a new
            // model reply — deliberately narrow (see `is_confirmation_reply`)
            // so a stray "no" or a pivot to a new question can never be
            // mistaken for a green light.
            if let Some(pending) = pending_actions.remove(&chat_id) {
                if is_confirmation_reply(text) {
                    let db = app.state::<AppState>().db.clone();
                    let outcome = match pending {
                        PendingChannelAction::SendEmail { to, subject, body } => {
                            crate::commands::execute_confirmed_agent_action(
                                &db,
                                crate::commands::PendingAgentAction::Mail {
                                    provider: crate::commands::WorkspaceMailProvider::Google,
                                    request: crate::commands::GmailSendRequest {
                                        to: vec![to],
                                        cc: None,
                                        bcc: None,
                                        subject,
                                        body,
                                        attachments: None,
                                    },
                                },
                            )
                        }
                        PendingChannelAction::CreateEvent {
                            title,
                            start_rfc3339,
                            end_rfc3339,
                            provider,
                        } => crate::commands::execute_confirmed_agent_action(
                            &db,
                            crate::commands::PendingAgentAction::CalendarCreate {
                                provider,
                                request: crate::commands::GoogleCalendarEventRequest {
                                    summary: title,
                                    description: None,
                                    location: None,
                                    start_rfc3339,
                                    end_rfc3339,
                                    all_day: Some(false),
                                    time_zone: None,
                                    attendees: None,
                                    calendar_id: None,
                                    send_updates: None,
                                },
                                human_when: String::new(),
                            },
                        ),
                        PendingChannelAction::CreateReminder { title, due_rfc3339 } => {
                            crate::commands::execute_confirmed_agent_action(
                                &db,
                                crate::commands::PendingAgentAction::ReminderCreate {
                                    title,
                                    due_rfc3339,
                                },
                            )
                        }
                        PendingChannelAction::CreateGitHubIssue { repo, title, body } => {
                            crate::commands::execute_confirmed_agent_action(
                                &db,
                                crate::commands::PendingAgentAction::GitHubIssue {
                                    request: crate::commands::GitHubIssueCreateRequest {
                                        repo,
                                        title,
                                        body,
                                    },
                                },
                            )
                        }
                        PendingChannelAction::CreateNotionPage { title, markdown } => {
                            crate::commands::execute_confirmed_agent_action(
                                &db,
                                crate::commands::PendingAgentAction::NotionPageCreate {
                                    request: crate::commands::NotionPageCreateRequest {
                                        title,
                                        markdown,
                                        parent_page_id: None,
                                    },
                                },
                            )
                        }
                        PendingChannelAction::UploadDropboxFile { title, content } => {
                            crate::commands::execute_confirmed_agent_action(
                                &db,
                                crate::commands::PendingAgentAction::DropboxTextUpload {
                                    request: crate::commands::DropboxTextUploadRequest {
                                        title,
                                        content,
                                        path: None,
                                    },
                                },
                            )
                        }
                    };
                    let reply_text = match outcome {
                        Ok(message) => message,
                        Err(error) => format!("That didn't go through: {error}"),
                    };
                    let _ = send_telegram_text(&client, &config.bot_token, chat_id, &reply_text);
                    emit_activity(&app, &config.id, "action", reply_text);
                } else {
                    let _ = send_telegram_text(
                        &client,
                        &config.bot_token,
                        chat_id,
                        "Okay, I won't do that.",
                    );
                }
                continue;
            }

            emit_activity(
                &app,
                &config.id,
                "message",
                format!("Message from {sender}"),
            );
            let coordinator = app.state::<AppState>().work_queue.clone();
            let ticket_id = format!("telegram:{}:{update_id}", config.id);
            let snapshot = match crate::work_queue::enqueue_with_event(
                &app,
                &coordinator,
                ticket_id.clone(),
                "agent",
                config.id.clone(),
                config.name.clone(),
                format!("Telegram reply for {sender}"),
            ) {
                Ok(snapshot) => snapshot,
                Err(_) => continue,
            };
            let queue_position = snapshot
                .items
                .iter()
                .find(|item| item.id == ticket_id)
                .map(|item| item.queue_position)
                .unwrap_or(1);
            if queue_position > 1 {
                let _ = send_telegram_text(
                    &client,
                    &config.bot_token,
                    chat_id,
                    &format!(
                        "I’m queued at position {queue_position} and will reply automatically."
                    ),
                );
            }
            match coordinator.wait_for_turn(&ticket_id, Some(stop.as_ref())) {
                Ok(crate::work_queue::WaitForTurnOutcome::Acquired) => {}
                _ => {
                    crate::work_queue::emit_snapshot(&app, &coordinator);
                    continue;
                }
            }
            let _completion = WorkCompletion {
                app: app.clone(),
                coordinator,
                ticket_id,
            };
            send_typing(&client, &config.bot_token, chat_id);
            let history = histories.entry(chat_id).or_default();
            let history_text = compact_history(history);
            // Read-only app context and write actions are owner-only, full
            // stop — a publicly shared bot (access_mode "everyone") must
            // never see the owner's inbox/calendar/files or be able to send
            // as them, even if `tools`/`actions` somehow has entries.
            let is_owner_agent = config.access_mode == "owner";
            let tool_context = if is_owner_agent && !config.tools.is_empty() {
                crate::commands::gather_agent_tool_context(&app, &config.tools)
            } else {
                String::new()
            };
            let action_instructions = if is_owner_agent && !config.actions.is_empty() {
                crate::commands::build_agent_action_instructions(&config.actions)
            } else {
                String::new()
            };
            let expressive = config.reply_style == "expressive";
            // The placeholder message becomes the final reply via
            // `send_or_edit_telegram_text` below — spawned on its own thread
            // since `generate_channel_agent_reply` blocks this thread for the
            // whole generation.
            let ticker = expressive
                .then(|| {
                    send_telegram_placeholder(
                        &client,
                        &config.bot_token,
                        chat_id,
                        "📖 Reading your message.",
                    )
                })
                .and_then(Result::ok)
                .map(|message_id| {
                    let stop = Arc::new(AtomicBool::new(false));
                    let handle = {
                        let client = client.clone();
                        let token = config.bot_token.clone();
                        let stop = stop.clone();
                        std::thread::spawn(move || {
                            run_expressive_ticker(client, token, chat_id, message_id, stop)
                        })
                    };
                    (message_id, stop, handle)
                });
            let reply = crate::commands::generate_channel_agent_reply(
                &app,
                &config.name,
                &config.instructions,
                sender,
                text,
                &history_text,
                &tool_context,
                &action_instructions,
                expressive,
            );
            let placeholder_message_id = ticker.as_ref().map(|(message_id, ..)| *message_id);
            if let Some((_, stop, handle)) = ticker {
                stop.store(true, Ordering::Relaxed);
                let _ = handle.join();
            }

            match reply {
                Ok(reply) => {
                    let outgoing = if is_owner_agent && !config.actions.is_empty() {
                        match parse_channel_action_marker(&reply) {
                            Some((action, fields)) => {
                                match build_pending_action(&app, &action, &fields) {
                                    Ok((pending, preview)) => {
                                        pending_actions.insert(chat_id, pending);
                                        preview
                                    }
                                    Err(message) => message,
                                }
                            }
                            None => reply.clone(),
                        }
                    } else {
                        reply.clone()
                    };
                    match send_or_edit_telegram_text(
                        &client,
                        &config.bot_token,
                        chat_id,
                        placeholder_message_id,
                        &outgoing,
                    ) {
                        Ok(()) => {
                            history.push_back((text.to_string(), reply));
                            while history.len() > 6 {
                                history.pop_front();
                            }
                            emit_activity(
                                &app,
                                &config.id,
                                "reply",
                                format!("Replied to {sender}"),
                            );
                        }
                        Err(error) => {
                            emit_activity(
                                &app,
                                &config.id,
                                "error",
                                format!("Telegram reply delivery failed: {error}"),
                            );
                            emit_current_runner_status(
                                &app,
                                &runtime,
                                &config.id,
                                &stop,
                                format!(
                                    "A reply could not be delivered; the agent is still listening ({error})"
                                ),
                            );
                        }
                    }
                }
                Err(error) => {
                    let _ = send_or_edit_telegram_text(
                        &client,
                        &config.bot_token,
                        chat_id,
                        placeholder_message_id,
                        "I couldn't answer that just now. Make sure GreenCube has a local model installed, then try again.",
                    );
                    emit_activity(&app, &config.id, "error", error);
                }
            }
        }
    }

    remove_current_runner_with_status(&app, &runtime, &config.id, &stop, "Agent stopped");
}

fn start_runner(app: AppHandle, config: SavedTelegramAgent, runtime: ChannelAgentRuntime) {
    let stop = Arc::new(AtomicBool::new(false));
    set_runtime_status(&runtime, &config.id, "Starting Telegram listener");
    if let Ok(mut running) = runtime.running.lock() {
        if let Some(previous) = running.insert(config.id.clone(), stop.clone()) {
            previous.store(true, Ordering::Relaxed);
        }
    }
    let agent_id = config.id.clone();
    let panic_app = app.clone();
    let panic_stop = stop.clone();
    let panic_runtime = runtime.clone();
    std::thread::spawn(move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_telegram_loop(app, config, stop, runtime)
        }));
        if outcome.is_err() {
            remove_current_runner_with_status(
                &panic_app,
                &panic_runtime,
                &agent_id,
                &panic_stop,
                "The agent stopped unexpectedly. Turn it on to retry.",
            );
        }
    });
}

#[tauri::command]
pub async fn test_telegram_agent(bot_token: String) -> Result<TelegramConnectionResult, String> {
    let result = tauri::async_runtime::spawn_blocking(move || validate_bot_token(&bot_token))
        .await
        .map_err(|_| "The Telegram connection test stopped unexpectedly.".to_string())?;
    match result {
        Ok(bot) => {
            let username = bot.username.unwrap_or_default();
            Ok(TelegramConnectionResult {
                ok: true,
                username: username.clone(),
                display_name: bot.first_name,
                message: format!("Connected to @{username}"),
            })
        }
        Err(message) => Ok(TelegramConnectionResult {
            ok: false,
            username: String::new(),
            display_name: String::new(),
            message,
        }),
    }
}

/// Tool ids allowed for messaging agents — kept in one place so a garbage or
/// no-longer-supported id from an old save can never sneak into the context
/// gatherer's match arms.
const KNOWN_AGENT_TOOLS: &[&str] = &[
    "gmail",
    "calendar",
    "outlook_calendar",
    "apple_calendar",
    "apple_mail",
    "apple_contacts",
    "apple_reminders",
    "github",
    "notion",
    "dropbox",
    "memory",
];

/// Write actions — a separate allowlist from KNOWN_AGENT_TOOLS on purpose:
/// these change something real (send an email, create an event), so they get
/// their own confirm-by-reply flow in `run_telegram_loop` rather than just
/// flowing into `gather_agent_tool_context`'s read-only prompt injection.
/// "calendar_create" covers Google, Outlook, and Apple/iCloud — whichever is
/// connected (see `commands::resolve_calendar_write_provider`) — so it
/// doesn't need a separate "apple_calendar_create" entry.
const KNOWN_AGENT_ACTIONS: &[&str] = &[
    "gmail_send",
    "calendar_create",
    "reminder_create",
    "github_issue_create",
    "notion_page_create",
    "dropbox_upload",
];

/// Reply styles a channel agent can present in: "standard" is plain text,
/// "expressive" narrates progress ("📖 Reading…", "🧠 Thinking…") into the
/// chat message while it works, then edits in a final answer written with
/// more emoji. Purely cosmetic — never gated behind `access_mode`, unlike
/// `tools`/`actions`, since it changes no data access or capability.
const KNOWN_REPLY_STYLES: &[&str] = &["standard", "expressive"];

#[tauri::command]
pub async fn start_telegram_agent(
    agent_id: String,
    name: String,
    instructions: String,
    bot_token: Option<String>,
    bot_username: Option<String>,
    access_mode: Option<String>,
    mode: Option<String>,
    allow_project_commands: Option<bool>,
    tools: Option<Vec<String>>,
    actions: Option<Vec<String>>,
    reply_style: Option<String>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<ChannelAgentStatus, String> {
    let operation_gate = coding_agent_operation_gate(&state.channel_agents, &agent_id)?;
    let provided_token = bot_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(ToString::to_string);
    let (token, initial_previous) = {
        let _operation_guard = operation_gate
            .lock()
            .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;
        let saved = load_saved_agents(&state)?;
        let previous = saved.into_iter().find(|agent| agent.id == agent_id);
        let token = provided_token
            .clone()
            .or_else(|| previous.as_ref().map(|agent| agent.bot_token.clone()))
            .ok_or_else(|| "Paste the Telegram token before turning this agent on.".to_string())?;
        (token, previous)
    };

    let token_for_test = token.clone();
    let identity =
        tauri::async_runtime::spawn_blocking(move || validate_bot_token(&token_for_test))
            .await
            .map_err(|_| "The Telegram connection test stopped unexpectedly.".to_string())??;
    let _operation_guard = operation_gate
        .lock()
        .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;
    let saved = load_saved_agents(&state)?;
    let previous = saved.iter().find(|agent| agent.id == agent_id);
    if previous != initial_previous.as_ref() {
        return Err(
            "This agent changed while its Telegram connection was being tested. Try again."
                .to_string(),
        );
    }
    let username = identity.username.or(bot_username).unwrap_or_default();
    if saved
        .iter()
        .any(|agent| agent.id != agent_id && agent.bot_token == token)
    {
        return Err(
            "That Telegram bot is already connected to another agent. Use a separate BotFather token."
                .to_string(),
        );
    }
    let requested_mode = mode
        .as_deref()
        .or_else(|| previous.map(|agent| normalized_agent_mode(&agent.mode)))
        .unwrap_or("messaging");
    let mode = normalized_agent_mode(requested_mode).to_string();
    let access_mode = if mode == "coding" {
        "owner".to_string()
    } else {
        match access_mode.as_deref() {
            Some("everyone") => "everyone".to_string(),
            _ => "owner".to_string(),
        }
    };
    // Defense in depth: app-access tools/actions only ever apply to
    // owner-only agents. Enforced again in `run_telegram_loop`, but a bad
    // request should never even get to save these against a public bot.
    let tools = if mode == "messaging" && access_mode == "owner" {
        tools
            .unwrap_or_default()
            .into_iter()
            .filter(|tool| KNOWN_AGENT_TOOLS.contains(&tool.as_str()))
            .collect()
    } else {
        Vec::new()
    };
    let actions = if mode == "messaging" && access_mode == "owner" {
        actions
            .unwrap_or_default()
            .into_iter()
            .filter(|action| KNOWN_AGENT_ACTIONS.contains(&action.as_str()))
            .collect()
    } else {
        Vec::new()
    };
    // Reply style is a display choice, not app access — allowed regardless
    // of access_mode, unlike tools/actions above.
    let reply_style = reply_style
        .filter(|style| KNOWN_REPLY_STYLES.contains(&style.as_str()))
        .unwrap_or_else(|| "standard".to_string());
    let previous_snapshot = initial_previous;
    let same_verified_coding_agent = previous.is_some_and(|agent| {
        normalized_agent_mode(&agent.mode) == "coding"
            && mode == "coding"
            && agent.bot_token == token
            && agent.owner_chat_id.is_some()
    });
    let owner_chat_id = if mode == "coding" {
        same_verified_coding_agent
            .then(|| previous.and_then(|agent| agent.owner_chat_id))
            .flatten()
    } else if previous.is_some_and(|agent| agent.bot_token == token) {
        previous.and_then(|agent| agent.owner_chat_id)
    } else {
        None
    };
    let workspace_path = if mode == "coding" {
        provision_coding_workspace(&app, &agent_id)?
    } else {
        String::new()
    };
    let pairing_code = if mode == "coding" && owner_chat_id.is_none() {
        previous
            .filter(|agent| {
                normalized_agent_mode(&agent.mode) == "coding"
                    && agent.bot_token == token
                    && agent.owner_chat_id.is_none()
            })
            .and_then(|agent| agent.pairing_code.clone())
            .or_else(|| Some(new_pairing_code()))
    } else {
        None
    };
    let config = SavedTelegramAgent {
        id: agent_id.clone(),
        name: name.trim().to_string(),
        instructions: instructions.trim().to_string(),
        bot_token: token,
        bot_username: username.clone(),
        access_mode: access_mode.clone(),
        owner_chat_id,
        enabled: true,
        mode: mode.clone(),
        workspace_path: workspace_path.clone(),
        allow_project_commands: if mode == "coding" {
            allow_project_commands
                .or_else(|| previous.map(|agent| agent.allow_project_commands))
                .unwrap_or(false)
        } else {
            false
        },
        pairing_code: pairing_code.clone(),
        tools,
        actions,
        reply_style,
        local_only: false,
    };
    update_saved_agents(&state, |agents| {
        if agents.iter().find(|agent| agent.id == agent_id) != previous_snapshot.as_ref() {
            return Err(
                "This agent changed while its Telegram connection was being tested. Try again."
                    .to_string(),
            );
        }
        if agents
            .iter()
            .any(|agent| agent.id != agent_id && agent.bot_token == config.bot_token)
        {
            return Err(
                "That Telegram bot is already connected to another agent. Use a separate BotFather token."
                    .to_string(),
            );
        }
        if let Some(existing) = agents.iter_mut().find(|agent| agent.id == agent_id) {
            *existing = config.clone();
        } else {
            agents.push(config.clone());
        }
        Ok(())
    })?;
    start_runner(app, config, state.channel_agents.clone());

    Ok(ChannelAgentStatus {
        agent_id,
        channel: "telegram".to_string(),
        running: true,
        connected: true,
        account_label: format!("@{username}"),
        access_mode,
        owner_claimed: owner_chat_id.is_some(),
        mode,
        workspace_path: (!workspace_path.is_empty()).then_some(workspace_path),
        pairing_code,
        status_message: "Starting Telegram listener".to_string(),
    })
}

#[tauri::command]
pub fn get_coding_agent_sessions(
    state: State<AppState>,
) -> Result<Vec<CodingAgentSessionSnapshot>, String> {
    state.channel_agents.coding_sessions(&state.work_queue)
}

#[tauri::command]
pub async fn get_coding_agent_sandbox_status(
) -> Result<crate::code_sandbox::CodingSandboxStatus, String> {
    tauri::async_runtime::spawn_blocking(crate::code_sandbox::status)
        .await
        .map_err(|_| "The isolated-runner status check stopped unexpectedly.".to_string())
}

#[tauri::command]
pub async fn prepare_coding_agent_sandbox(
) -> Result<crate::code_sandbox::CodingSandboxStatus, String> {
    tauri::async_runtime::spawn_blocking(crate::code_sandbox::prepare_image)
        .await
        .map_err(|_| "The isolated runner setup stopped unexpectedly.".to_string())?
}

#[tauri::command]
pub async fn list_coding_agent_checkpoints(
    agent_id: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<crate::code_checkpoints::CodeCheckpoint>, String> {
    let workspace = resolve_saved_coding_workspace(&state, &app, &agent_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::code_checkpoints::list_code_checkpoints(&workspace)
    })
    .await
    .map_err(|_| "Checkpoint history stopped unexpectedly.".to_string())?
}

#[tauri::command]
pub async fn get_coding_agent_checkpoint_diff(
    agent_id: String,
    checkpoint_id: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<crate::code_checkpoints::CodeCheckpointDiff, String> {
    let workspace = resolve_saved_coding_workspace(&state, &app, &agent_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::code_checkpoints::diff_code_checkpoint(&workspace, &checkpoint_id)
    })
    .await
    .map_err(|_| "Checkpoint comparison stopped unexpectedly.".to_string())?
}

#[tauri::command]
pub async fn restore_coding_agent_checkpoint(
    agent_id: String,
    checkpoint_id: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<crate::code_checkpoints::CodeCheckpointRestore, String> {
    let runtime = state.channel_agents.clone();
    let operation_gate = coding_agent_operation_gate(&runtime, &agent_id)?;
    let operation_guard = operation_gate
        .lock()
        .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;
    let workspace = resolve_saved_coding_workspace(&state, &app, &agent_id)?;
    let coordinator = state.work_queue.clone();
    let ticket_id = format!(
        "code-checkpoint-restore:{}:{}",
        agent_id,
        uuid::Uuid::new_v4()
    );
    let cancellation = Arc::new(AtomicBool::new(false));
    let restore_registration =
        reserve_coding_restore(&runtime, &agent_id, &ticket_id, cancellation.clone())?;
    crate::work_queue::enqueue_with_event(
        &app,
        &coordinator,
        ticket_id.clone(),
        "code",
        agent_id.clone(),
        "Checkpoint restore",
        "Restore coding-agent workspace history",
    )?;
    drop(operation_guard);
    tauri::async_runtime::spawn_blocking(move || {
        restore_coding_agent_checkpoint_blocking(
            agent_id,
            checkpoint_id,
            workspace,
            runtime,
            coordinator,
            app,
            ticket_id,
            cancellation,
            restore_registration,
        )
    })
    .await
    .map_err(|_| "Checkpoint restore stopped unexpectedly.".to_string())?
}

fn restore_coding_agent_checkpoint_blocking(
    agent_id: String,
    checkpoint_id: String,
    workspace: String,
    runtime: ChannelAgentRuntime,
    coordinator: crate::work_queue::WorkCoordinator,
    app: AppHandle,
    ticket_id: String,
    cancellation: Arc<AtomicBool>,
    restore_registration: CodingRestoreRegistration,
) -> Result<crate::code_checkpoints::CodeCheckpointRestore, String> {
    // Restore participates in the same global FIFO lease as project
    // generation, manual project tasks, Telegram agents, and automations.
    // Once this ticket reaches the front, no ordinary Code workspace worker
    // can mutate the folder until the restore completes.
    match coordinator.wait_for_turn(&ticket_id, Some(cancellation.as_ref())) {
        Ok(crate::work_queue::WaitForTurnOutcome::Acquired) => {}
        Ok(crate::work_queue::WaitForTurnOutcome::Cancelled) => {
            crate::work_queue::emit_snapshot(&app, &coordinator);
            return Err("The checkpoint restore was cancelled while waiting.".to_string());
        }
        Err(error) => {
            let _ = crate::work_queue::cancel_with_event(&app, &coordinator, &ticket_id);
            return Err(error);
        }
    }
    let _completion = WorkCompletion {
        app: app.clone(),
        coordinator: coordinator.clone(),
        ticket_id: ticket_id.clone(),
    };
    mark_coding_restore_working(&runtime, &agent_id, &ticket_id)?;

    // A cancellation can promote the restore just before the former owner
    // commits its terminal session/deregistration. Later same-agent work cannot
    // enter while the restore reservation exists, so any remaining entry here
    // is necessarily predecessor cleanup. Give that bounded bookkeeping window
    // time to settle instead of falsely rejecting an in-order restore.
    let cleanup_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let has_registered_job = runtime
            .coding_jobs
            .lock()
            .map_err(|_| "Coding-agent task state is unavailable.".to_string())?
            .get(&agent_id)
            .is_some_and(|jobs| !jobs.is_empty());
        if !has_registered_job && !runtime.has_active_coding_session(&agent_id) {
            break;
        }
        if Instant::now() >= cleanup_deadline {
            return Err(
                "The prior coding task did not finish its terminal bookkeeping before the restore deadline. Try the restore again."
                    .to_string(),
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let restored = crate::code_checkpoints::restore_code_checkpoint(&workspace, &checkpoint_id);
    drop(restore_registration);
    drop(_completion);
    restored
}

/// Vibecoder Code needs a coding agent without first setting up Telegram:
/// someone who wants a bakery website should not have to create a bot. This
/// saves (or reuses) a local-only coding agent with its own provisioned
/// workspace and returns that workspace. Its tasks run through
/// `start_coding_agent_task` exactly like any other coding agent's; the only
/// difference is that nothing ever starts a Telegram listener for it.
#[tauri::command]
pub fn ensure_local_coding_agent(
    agent_id: String,
    name: String,
    state: State<AppState>,
    app: AppHandle,
) -> Result<String, String> {
    let agent_id = agent_id.trim().to_string();
    if agent_id.is_empty() || agent_id.len() > 80 {
        return Err("That project needs a short identifier.".to_string());
    }
    let name = name.trim().chars().take(80).collect::<String>();
    let name = if name.is_empty() { "Project".to_string() } else { name };
    let operation_gate = coding_agent_operation_gate(&state.channel_agents, &agent_id)?;
    let _operation_guard = operation_gate
        .lock()
        .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;

    let existing = load_saved_agents(&state)?
        .into_iter()
        .find(|agent| agent.id == agent_id);
    if let Some(agent) = &existing {
        if !agent.local_only {
            return Err(
                "That identifier belongs to a Telegram agent. Choose another project.".to_string(),
            );
        }
    }
    let workspace_path = provision_coding_workspace(&app, &agent_id)?;
    upsert_saved_agent(
        &state,
        SavedTelegramAgent {
            id: agent_id,
            name,
            instructions: existing
                .as_ref()
                .map(|agent| agent.instructions.clone())
                .unwrap_or_default(),
            bot_token: String::new(),
            bot_username: String::new(),
            access_mode: "owner".to_string(),
            owner_chat_id: None,
            enabled: true,
            mode: "coding".to_string(),
            workspace_path: workspace_path.clone(),
            // No isolated runner is assumed. Verification that needs one is
            // skipped rather than silently falling back to the host.
            allow_project_commands: existing
                .as_ref()
                .is_some_and(|agent| agent.allow_project_commands),
            pairing_code: None,
            tools: Vec::new(),
            actions: Vec::new(),
            reply_style: "standard".to_string(),
            local_only: true,
        },
    )?;
    Ok(workspace_path)
}

/// What `open_coding_project` actually opened, so the UI can say it plainly.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedCodingProject {
    /// "page" when a web page was opened in the browser, "folder" otherwise.
    pub kind: String,
    pub path: String,
}

/// What Open should do with a project, decided before anything is launched.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodingProjectOpenPlan {
    /// "page" (a file to open), "app" (needs its dev server running first),
    /// or "folder" (nothing runnable in there).
    pub kind: String,
    pub path: String,
    /// The app has never been set up, so its parts must be downloaded once.
    pub needs_install: bool,
}

/// A project with a page is opened as a page even when it could also run: a
/// built `dist/index.html` opens instantly, and starting a dev server to show
/// the same thing would make Open slower for no gain.
fn open_kind_for(has_page: bool, has_dev_task: bool) -> &'static str {
    if has_page {
        "page"
    } else if has_dev_task {
        "app"
    } else {
        "folder"
    }
}

/// Only a preview this app started itself, on this machine. The URL comes back
/// to us from the frontend, so it is checked rather than trusted.
fn is_local_preview_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| url.strip_prefix("http://localhost:"))
    else {
        return false;
    };
    let port = rest.split('/').next().unwrap_or_default();
    // Plain address characters only: the rest reached `cmd /C start`, where
    // & | ^ < > and quotes start or redirect another command.
    let plain = rest
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._~-:?=#%+,".contains(c));
    plain && !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok()
}

/// Decides what Open will do, without launching anything, so the screen can say
/// "Getting your app ready" before a dev server takes its time starting.
#[tauri::command]
pub fn plan_coding_project_open(
    agent_id: String,
    state: State<AppState>,
    app: AppHandle,
) -> Result<CodingProjectOpenPlan, String> {
    let workspace = resolve_saved_coding_workspace(&state, &app, &agent_id)?;
    let workspace_path = PathBuf::from(&workspace)
        .canonicalize()
        .map_err(|_| "This project's folder is no longer available.".to_string())?;
    let has_page = project_entry_page(&workspace_path).is_some();
    let tasks = crate::code_runtime::inspect_code_project_tasks(
        workspace_path.to_string_lossy().into_owned(),
    )
    .ok();
    let has_dev_task = tasks
        .as_ref()
        .is_some_and(|tasks| tasks.available_tasks.iter().any(|task| task == "dev"));
    let needs_install = tasks.as_ref().is_some_and(|tasks| {
        !tasks.has_node_modules
            && tasks
                .available_tasks
                .iter()
                .any(|task| task == "install")
    });
    Ok(CodingProjectOpenPlan {
        kind: open_kind_for(has_page, has_dev_task).to_string(),
        path: workspace_path.to_string_lossy().into_owned(),
        needs_install: has_dev_task && needs_install,
    })
}

/// Opens a running local preview in the person's browser.
#[tauri::command]
pub fn open_local_preview(url: String) -> Result<(), String> {
    if !is_local_preview_url(&url) {
        return Err("That is not a local preview address.".to_string());
    }
    // No shell in between: the address is handed to Windows' URL handler as one
    // argument, as every other link the app opens is.
    #[cfg(target_os = "windows")]
    let launched = std::process::Command::new("rundll32.exe").no_console_window()
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn();
    #[cfg(target_os = "macos")]
    let launched = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let launched = std::process::Command::new("xdg-open").arg(&url).spawn();
    launched.map_err(|error| format!("Could not open the app: {error}"))?;
    Ok(())
}

/// The candidates a small web project is opened from, in order. Built output
/// wins over source, because `dist/index.html` is what a finished site serves.
const PROJECT_ENTRY_PAGES: [&str; 4] = [
    "dist/index.html",
    "build/index.html",
    "index.html",
    "public/index.html",
];

/// Pick what "Open" should show for a finished project, or None to fall back
/// to the folder. Pure so it can be tested without a real workspace.
fn project_entry_page(workspace: &std::path::Path) -> Option<PathBuf> {
    PROJECT_ENTRY_PAGES
        .iter()
        .map(|relative| workspace.join(relative))
        .find(|candidate| candidate.is_file())
}

/// Vibecoder's Open button. Normal people should never need to know what a
/// project folder or localhost is: this opens the site in the browser when the
/// project has a page, and the folder when it does not. The workspace is always
/// re-derived from the saved agent id, never taken from the frontend, and the
/// opened file must sit inside it.
#[tauri::command]
pub fn open_coding_project(
    agent_id: String,
    // "Show files" next to Open: the folder, even when there is a page.
    folder: Option<bool>,
    // When true, return the local page_server URL for the in-app preview iframe
    // instead of launching an external browser window.
    in_app: Option<bool>,
    state: State<AppState>,
    app: AppHandle,
) -> Result<OpenedCodingProject, String> {
    let workspace = resolve_saved_coding_workspace(&state, &app, &agent_id)?;
    let workspace_path = PathBuf::from(&workspace)
        .canonicalize()
        .map_err(|_| "This project's folder is no longer available.".to_string())?;
    let entry = if folder.unwrap_or(false) {
        None
    } else {
        project_entry_page(&workspace_path)
    };
    let (kind, target) = match entry {
        Some(page) => {
            let page = page
                .canonicalize()
                .map_err(|_| "This project's page is no longer available.".to_string())?;
            if !page.starts_with(&workspace_path) {
                return Err("That page is outside this project.".to_string());
            }
            ("page", page)
        }
        None => ("folder", workspace_path.clone()),
    };
    // A page is served from this computer rather than opened as a file: from a
    // file, browsers refuse its module scripts and the page stays blank
    // (2026-10-23). If the server cannot start, the file is still better than
    // nothing.
    if kind == "page" {
        if let Ok(url) = crate::page_server::url_for(&workspace_path, &target) {
            if !in_app.unwrap_or(false) {
                open_local_preview(url.clone())?;
            }
            return Ok(OpenedCodingProject { kind: kind.to_string(), path: url });
        }
    }
    let target_text = target.to_string_lossy().into_owned();
    #[cfg(target_os = "windows")]
    let launched = std::process::Command::new("explorer.exe").arg(&target_text).spawn();
    #[cfg(target_os = "macos")]
    let launched = std::process::Command::new("open").arg(&target_text).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let launched = std::process::Command::new("xdg-open").arg(&target_text).spawn();
    launched.map_err(|error| format!("Could not open the project: {error}"))?;
    Ok(OpenedCodingProject {
        kind: kind.to_string(),
        path: target_text,
    })
}

#[tauri::command]
pub fn start_coding_agent_task(
    agent_id: String,
    prompt: String,
    reference_context: Option<String>,
    // The AI picked in the Vibecoder composer. None keeps the automatic choice.
    model_id: Option<String>,
    // "manual" (default), "auto" or "plan". See `code_review`.
    build_mode: Option<String>,
    state: State<AppState>,
    app: AppHandle,
) -> Result<CodingAgentTaskStart, String> {
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("Describe what the coding agent should build or change.".to_string());
    }
    if prompt.chars().count() > 20_000 {
        return Err(
            "That coding request is too long. Keep it under 20,000 characters.".to_string(),
        );
    }
    let reference_context = reference_context
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if reference_context
        .as_ref()
        .is_some_and(|value| value.chars().count() > 12_000)
    {
        return Err("Approved online code references exceeded the safe context limit.".to_string());
    }
    let operation_gate = coding_agent_operation_gate(&state.channel_agents, &agent_id)?;
    let operation_guard = operation_gate
        .lock()
        .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;
    if state.channel_agents.has_active_coding_session(&agent_id) {
        return Err(
            "This coding agent already has a queued or working task. Stop it or wait for it to finish."
                .to_string(),
        );
    }

    let mut config = load_saved_agents(&state)?
        .into_iter()
        .find(|agent| agent.id == agent_id)
        .ok_or_else(|| {
            "This coding agent is not connected yet. Finish its Telegram setup first.".to_string()
        })?;
    if !config.enabled {
        return Err("Enable this coding agent before starting a Code-tab task.".to_string());
    }
    if normalized_agent_mode(&config.mode) != "coding" {
        return Err("Only coding agents can run tasks from the Code tab.".to_string());
    }
    if config.workspace_path.trim().is_empty() {
        config.workspace_path = provision_coding_workspace(&app, &config.id)?;
        upsert_saved_agent(&state, config.clone())?;
    }

    let coordinator = state.work_queue.clone();
    let ticket_id = format!("code-agent:{}:{}", config.id, uuid::Uuid::new_v4());
    let restore_gate = state
        .channel_agents
        .coding_restores
        .lock()
        .map_err(|_| "Coding-agent restore state is unavailable.".to_string())?;
    if restore_gate.contains_key(&config.id) {
        return Err(
            "A checkpoint restore for this coding agent is queued or working. Wait for it to finish before starting another task."
                .to_string(),
        );
    }
    let queue = crate::work_queue::enqueue_with_event(
        &app,
        &coordinator,
        ticket_id.clone(),
        "code",
        config.id.clone(),
        config.name.clone(),
        prompt.chars().take(140).collect::<String>(),
    )?;
    let queue_position = queue
        .items
        .iter()
        .find(|item| item.id == ticket_id)
        .map(|item| item.queue_position)
        .unwrap_or(1);
    let runtime_state = if queue_position == 1 {
        CodingAgentRuntimeState::Working
    } else {
        CodingAgentRuntimeState::Waiting
    };
    let cancellation = Arc::new(AtomicBool::new(false));
    register_coding_job(
        &state.channel_agents,
        &config.id,
        &ticket_id,
        cancellation.clone(),
    );
    let session = match state.channel_agents.begin_coding_session(
        &app,
        &config.id,
        &ticket_id,
        "code",
        &prompt,
        &config.workspace_path,
        runtime_state,
        queue_position,
    ) {
        Ok(session) => session,
        Err(error) => {
            remove_coding_job(&state.channel_agents, &config.id, &ticket_id);
            let _ = crate::work_queue::cancel_with_event(&app, &coordinator, &ticket_id);
            return Err(error);
        }
    };
    drop(restore_gate);
    drop(operation_guard);

    spawn_local_coding_job(
        app,
        config,
        state.channel_agents.clone(),
        coordinator,
        ticket_id,
        prompt,
        reference_context,
        model_id,
        crate::code_review::BuildMode::parse(build_mode.as_deref()),
        cancellation,
    );

    Ok(CodingAgentTaskStart {
        session,
        queue_position,
    })
}

#[tauri::command]
pub fn stop_coding_agent_task(
    agent_id: String,
    job_id: Option<String>,
    state: State<AppState>,
    app: AppHandle,
) -> Result<CodingAgentSessionSnapshot, String> {
    let expected_job_id = match job_id {
        Some(job_id) if !job_id.trim().is_empty() => job_id,
        _ => state
            .channel_agents
            .coding_sessions
            .lock()
            .ok()
            .and_then(|sessions| {
                sessions
                    .get(&agent_id)
                    .map(|session| session.job_id.clone())
            })
            .ok_or_else(|| "The coding task session is no longer available.".to_string())?,
    };
    state
        .channel_agents
        .stop_expected_coding_session(&app, &agent_id, &expected_job_id)?
        .ok_or_else(|| {
            "That coding task already finished or was replaced. Refresh before stopping it."
                .to_string()
        })
}

#[tauri::command]
pub fn stop_channel_agent(
    agent_id: String,
    state: State<AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let operation_gate = coding_agent_operation_gate(&state.channel_agents, &agent_id)?;
    let _operation_guard = operation_gate
        .lock()
        .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;
    if matches!(
        cancel_queued_coding_restore(&app, &state.channel_agents, &state.work_queue, &agent_id,)?,
        CancelRestoreOutcome::Working
    ) {
        return Err(
            "This coding agent is restoring a checkpoint. Wait for the restore to finish before stopping it."
                .to_string(),
        );
    }
    let mut runner_stopped = false;
    if let Ok(mut running) = state.channel_agents.running.lock() {
        if let Some(stop) = running.remove(&agent_id) {
            stop.store(true, Ordering::Relaxed);
            runner_stopped = true;
        }
    }
    set_runtime_status(&state.channel_agents, &agent_id, "Agent stopped");
    if runner_stopped {
        emit_status(&app, &agent_id, false, "Agent stopped");
    }
    request_coding_jobs_stop(&state.channel_agents, &agent_id);
    update_saved_agents(&state, |agents| {
        if let Some(agent) = agents.iter_mut().find(|agent| agent.id == agent_id) {
            agent.enabled = false;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn delete_channel_agent(
    agent_id: String,
    state: State<AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let operation_gate = coding_agent_operation_gate(&state.channel_agents, &agent_id)?;
    let _operation_guard = operation_gate
        .lock()
        .map_err(|_| "Coding-agent lifecycle state is unavailable.".to_string())?;
    if matches!(
        cancel_queued_coding_restore(&app, &state.channel_agents, &state.work_queue, &agent_id,)?,
        CancelRestoreOutcome::Working
    ) {
        return Err(
            "This coding agent is restoring a checkpoint. Wait for the restore to finish before deleting it."
                .to_string(),
        );
    }
    let mut runner_stopped = false;
    if let Ok(mut running) = state.channel_agents.running.lock() {
        if let Some(stop) = running.remove(&agent_id) {
            stop.store(true, Ordering::Relaxed);
            runner_stopped = true;
        }
    }
    set_runtime_status(&state.channel_agents, &agent_id, "Agent deleted");
    if runner_stopped {
        emit_status(&app, &agent_id, false, "Agent deleted");
    }
    request_coding_jobs_stop(&state.channel_agents, &agent_id);
    state.channel_agents.remove_coding_session(&agent_id);
    update_saved_agents(&state, |agents| {
        agents.retain(|agent| agent.id != agent_id);
        Ok(())
    })?;
    if let Ok(mut statuses) = state.channel_agents.status_messages.lock() {
        statuses.remove(&agent_id);
    }
    Ok(())
}

#[tauri::command]
pub fn get_channel_agent_statuses(
    state: State<AppState>,
) -> Result<Vec<ChannelAgentStatus>, String> {
    let saved = load_saved_agents(&state)?;
    let running = state
        .channel_agents
        .running
        .lock()
        .map_err(|e| format!("Agent status lock error: {e}"))?;
    let status_messages = state
        .channel_agents
        .status_messages
        .lock()
        .map_err(|e| format!("Agent status lock error: {e}"))?;
    Ok(saved
        .into_iter()
        .map(|agent| ChannelAgentStatus {
            agent_id: agent.id.clone(),
            channel: "telegram".to_string(),
            running: running.contains_key(&agent.id),
            connected: !agent.bot_token.is_empty(),
            account_label: format!("@{}", agent.bot_username),
            access_mode: agent.access_mode,
            owner_claimed: agent.owner_chat_id.is_some(),
            mode: normalized_agent_mode(&agent.mode).to_string(),
            workspace_path: (!agent.workspace_path.is_empty()).then_some(agent.workspace_path),
            pairing_code: agent.pairing_code,
            status_message: status_messages.get(&agent.id).cloned().unwrap_or_else(|| {
                if running.contains_key(&agent.id) {
                    "Telegram listener is running".to_string()
                } else if agent.enabled {
                    "Telegram listener is not running".to_string()
                } else {
                    "Agent is off".to_string()
                }
            }),
        })
        .collect())
}

pub fn resume_saved_agents(app: AppHandle) {
    let state = app.state::<AppState>();
    let Ok(agents) = update_saved_agents(&state, |agents| {
        for agent in agents.iter_mut() {
            agent.mode = normalized_agent_mode(&agent.mode).to_string();
            if agent.mode == "coding" {
                agent.access_mode = "owner".to_string();
                agent.tools.clear();
                agent.actions.clear();
                match provision_coding_workspace(&app, &agent.id) {
                    Ok(workspace) => agent.workspace_path = workspace,
                    Err(error) => {
                        agent.enabled = false;
                        agent.workspace_path.clear();
                        set_runtime_status(
                            &state.channel_agents,
                            &agent.id,
                            format!("Coding workspace unavailable: {error}"),
                        );
                        emit_status(
                            &app,
                            &agent.id,
                            false,
                            format!("Coding workspace unavailable: {error}"),
                        );
                    }
                }
                if !agent.local_only
                    && agent.owner_chat_id.is_none()
                    && agent.pairing_code.is_none()
                {
                    agent.pairing_code = Some(new_pairing_code());
                }
            }
        }
        Ok(agents.clone())
    }) else {
        return;
    };
    // A local-only agent has no bot token; a listener for it would only spin
    // on an authentication error. Its work runs through start_coding_agent_task.
    for agent in agents
        .into_iter()
        .filter(|agent| agent.enabled && !agent.local_only)
    {
        start_runner(app.clone(), agent, state.channel_agents.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_telegram_token_fails_before_network() {
        assert_eq!(
            validate_bot_token("  ").unwrap_err(),
            "Paste the bot token from BotFather."
        );
    }

    fn test_delivery_agent() -> SavedTelegramAgent {
        SavedTelegramAgent {
            id: "messenger".to_string(),
            name: "Messenger".to_string(),
            instructions: "Send useful updates.".to_string(),
            bot_token: "123:token".to_string(),
            bot_username: "green_cube_bot".to_string(),
            access_mode: "owner".to_string(),
            owner_chat_id: Some(42),
            enabled: true,
            mode: "messaging".to_string(),
            workspace_path: String::new(),
            allow_project_commands: false,
            pairing_code: None,
            tools: Vec::new(),
            actions: Vec::new(),
            reply_style: "standard".to_string(),
            local_only: false,
        }
    }

    #[test]
    fn a_project_that_only_runs_is_opened_as_an_app() {
        assert_eq!(open_kind_for(true, true), "page", "a page opens straight away");
        assert_eq!(open_kind_for(false, true), "app");
        assert_eq!(open_kind_for(false, false), "folder");
    }

    #[test]
    fn only_our_own_local_preview_can_be_opened() {
        assert!(is_local_preview_url("http://127.0.0.1:5173/"));
        assert!(is_local_preview_url("http://localhost:4173"));
        assert!(!is_local_preview_url("http://127.0.0.1:notaport/"));
        assert!(!is_local_preview_url("http://127.0.0.1:99999/"));
        assert!(!is_local_preview_url("https://example.com/"));
        assert!(!is_local_preview_url("file:///C:/Windows/System32"));
        assert!(!is_local_preview_url("http://127.0.0.1.evil.com/"));
        // The rest of the address reached `cmd /C start`, where & | ^ < > run
        // or redirect a second command (2026-10-18 night).
        assert!(!is_local_preview_url("http://127.0.0.1:5173/&calc.exe"));
        assert!(!is_local_preview_url("http://localhost:5173/|whoami"));
        assert!(!is_local_preview_url("http://127.0.0.1:5173/^&calc"));
        assert!(!is_local_preview_url("http://127.0.0.1:5173/ \"x\""));
        assert!(is_local_preview_url("http://127.0.0.1:5173/app/index.html?mode=dev#top"));
    }

    #[test]
    fn open_prefers_the_built_page_then_the_source_page_then_the_folder() {
        let root = std::env::temp_dir().join(format!("gc-open-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("dist")).unwrap();
        assert_eq!(project_entry_page(&root), None, "no page means open the folder");

        std::fs::write(root.join("index.html"), "<h1>source</h1>").unwrap();
        assert_eq!(project_entry_page(&root), Some(root.join("index.html")));

        std::fs::write(root.join("dist").join("index.html"), "<h1>built</h1>").unwrap();
        assert_eq!(
            project_entry_page(&root),
            Some(root.join("dist").join("index.html")),
            "a built site is what should open"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Every agent saved before Vibecoder existed is a Telegram agent. If the
    /// new flag defaulted to anything but false, launch would stop starting
    /// their listeners and every existing Telegram agent would go silent.
    #[test]
    fn agents_saved_before_local_only_existed_load_as_telegram_agents() {
        let saved = serde_json::json!({
            "id": "old", "name": "Old", "instructions": "", "bot_token": "123:t",
            "bot_username": "old_bot", "access_mode": "owner", "owner_chat_id": 7,
            "enabled": true, "mode": "coding", "workspace_path": ""
        });
        let agent: SavedTelegramAgent = serde_json::from_value(saved).expect("old agents still load");
        assert!(!agent.local_only);
    }

    #[test]
    fn automation_delivery_requires_an_enabled_private_claimed_messaging_agent() {
        let valid = test_delivery_agent();
        assert!(select_telegram_automation_delivery_agent(
            std::slice::from_ref(&valid),
            Some("messenger"),
        )
        .is_ok());

        let mut public = valid.clone();
        public.access_mode = "everyone".to_string();
        assert!(
            select_telegram_automation_delivery_agent(&[public], Some("messenger"))
                .unwrap_err()
                .contains("Only me")
        );

        let mut unclaimed = valid.clone();
        unclaimed.owner_chat_id = None;
        assert!(
            select_telegram_automation_delivery_agent(&[unclaimed], Some("messenger"))
                .unwrap_err()
                .contains("press Start")
        );

        let mut coding = valid;
        coding.mode = "coding".to_string();
        assert!(
            select_telegram_automation_delivery_agent(&[coding], Some("messenger"))
                .unwrap_err()
                .contains("Coding agents")
        );
    }

    #[test]
    fn stale_or_stopped_runner_identity_is_never_current() {
        let runtime = ChannelAgentRuntime::default();
        let current = Arc::new(AtomicBool::new(false));
        let stale = Arc::new(AtomicBool::new(false));
        runtime
            .running
            .lock()
            .unwrap()
            .insert("coder".to_string(), current.clone());

        assert!(runner_is_current(&runtime, "coder", &current));
        assert!(!runner_is_current(&runtime, "coder", &stale));
        current.store(true, Ordering::SeqCst);
        assert!(!runner_is_current(&runtime, "coder", &current));
    }

    #[test]
    fn compact_history_keeps_only_four_latest_turns_in_order() {
        let mut history = VecDeque::new();
        for index in 1..=6 {
            history.push_back((format!("u{index}"), format!("a{index}")));
        }
        let compact = compact_history(&history);
        assert!(!compact.contains("u1"));
        assert!(!compact.contains("u2"));
        assert!(compact.starts_with("User: u3\nAssistant: a3"));
        assert!(compact.ends_with("User: u6\nAssistant: a6"));
    }

    #[test]
    fn coding_mode_and_workspace_segment_are_strictly_normalized() {
        assert_eq!(normalized_agent_mode("coding"), "coding");
        assert_eq!(normalized_agent_mode("anything-else"), "messaging");
        let unsafe_segment = safe_workspace_segment("../agent id/../../secrets");
        assert!(unsafe_segment.starts_with("agentidsecrets-"));
        assert_eq!(unsafe_segment.len(), "agentidsecrets-".len() + 16);
        assert_eq!(
            safe_workspace_segment("../agent id/../../secrets"),
            unsafe_segment
        );
        assert_eq!(safe_workspace_segment("agent-safe_123"), "agent-safe_123");
    }

    #[test]
    fn legacy_coding_agents_do_not_gain_project_command_permission() {
        let legacy = serde_json::json!({
            "id": "agent-one",
            "name": "Coder",
            "instructions": "",
            "bot_token": "secret",
            "bot_username": "coder_bot",
            "access_mode": "owner",
            "owner_chat_id": 42,
            "enabled": true,
            "mode": "coding",
            "workspace_path": "C:\\agent\\Desktop",
            "pairing_code": null
        });
        let agent: SavedTelegramAgent = serde_json::from_value(legacy).unwrap();
        assert!(!agent.allow_project_commands);
    }

    #[test]
    fn pairing_codes_are_short_ascii_tokens() {
        let code = new_pairing_code();
        assert_eq!(code.len(), 8);
        assert!(code
            .chars()
            .all(|character| character.is_ascii_hexdigit() && !character.is_ascii_lowercase()));
    }

    fn test_coding_session() -> CodingAgentSessionSnapshot {
        CodingAgentSessionSnapshot {
            agent_id: "agent-one".to_string(),
            job_id: "job-one".to_string(),
            source: "code".to_string(),
            runtime_state: CodingAgentRuntimeState::Working,
            prompt: "Build it".to_string(),
            workspace_path: "C:\\agent\\Desktop".to_string(),
            phase: "writing".to_string(),
            planned_files: Vec::new(),
            current_file: Some("src/main.rs".to_string()),
            completed_files: 0,
            total_files: 1,
            output_preview: String::new(),
            output_chars: 0,
            verification_checks: Vec::new(),
            repair_attempt: 0,
            max_repair_attempts: 0,
            repair_diagnostic: None,
            files_changed: Vec::new(),
            pending_review: None,
            message: String::new(),
            queue_position: 1,
            queued_at_ms: 1,
            started_at_ms: Some(2),
            updated_at_ms: 3,
            activity: Vec::new(),
        }
    }

    #[test]
    fn coding_session_runtime_states_distinguish_active_from_terminal() {
        assert!(CodingAgentRuntimeState::Waiting.is_active());
        assert!(CodingAgentRuntimeState::Working.is_active());
        assert!(CodingAgentRuntimeState::Stopping.is_active());
        assert!(!CodingAgentRuntimeState::Completed.is_active());
        assert!(!CodingAgentRuntimeState::Unverified.is_active());
        assert!(!CodingAgentRuntimeState::Error.is_active());
        assert!(!CodingAgentRuntimeState::Stopped.is_active());
    }

    #[test]
    fn live_queue_snapshot_refreshes_a_waiting_session_position() {
        let mut session = test_coding_session();
        session.runtime_state = CodingAgentRuntimeState::Waiting;
        session.queue_position = 4;
        session.started_at_ms = None;
        let snapshot = crate::work_queue::WorkQueueSnapshot {
            revision: 2,
            runtime_state: crate::work_queue::WorkRuntimeState::Working,
            items: vec![crate::work_queue::WorkQueueItem {
                id: session.job_id.clone(),
                kind: "code".to_string(),
                source_id: session.agent_id.clone(),
                source_name: "Agent".to_string(),
                detail: "Queued project".to_string(),
                runtime_state: crate::work_queue::WorkRuntimeState::Waiting,
                queue_position: 2,
                queued_at_ms: 1,
                started_at_ms: None,
            }],
        };

        apply_live_queue_position(&mut session, &snapshot);
        assert_eq!(session.queue_position, 2);
        assert_eq!(session.runtime_state, CodingAgentRuntimeState::Waiting);
    }

    #[test]
    fn live_queue_snapshot_marks_a_promoted_session_as_starting() {
        let mut session = test_coding_session();
        session.runtime_state = CodingAgentRuntimeState::Waiting;
        session.phase = "queued".to_string();
        session.queue_position = 3;
        session.started_at_ms = None;
        let snapshot = crate::work_queue::WorkQueueSnapshot {
            revision: 3,
            runtime_state: crate::work_queue::WorkRuntimeState::Working,
            items: vec![crate::work_queue::WorkQueueItem {
                id: session.job_id.clone(),
                kind: "code".to_string(),
                source_id: session.agent_id.clone(),
                source_name: "Agent".to_string(),
                detail: "Queued project".to_string(),
                runtime_state: crate::work_queue::WorkRuntimeState::Working,
                queue_position: 1,
                queued_at_ms: 1,
                started_at_ms: Some(5),
            }],
        };

        apply_live_queue_position(&mut session, &snapshot);
        assert_eq!(session.queue_position, 1);
        assert_eq!(session.runtime_state, CodingAgentRuntimeState::Working);
        assert_eq!(session.phase, "starting");
        assert_eq!(session.started_at_ms, Some(5));
    }

    #[test]
    fn coding_restore_reservation_is_exclusive_and_released_by_guard() {
        let runtime = ChannelAgentRuntime::default();
        let first = reserve_coding_restore(
            &runtime,
            "agent-one",
            "restore-one",
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert!(reserve_coding_restore(
            &runtime,
            "agent-one",
            "restore-two",
            Arc::new(AtomicBool::new(false)),
        )
        .is_err());

        drop(first);
        assert!(reserve_coding_restore(
            &runtime,
            "agent-one",
            "restore-three",
            Arc::new(AtomicBool::new(false)),
        )
        .is_ok());
    }

    #[test]
    fn coding_output_preview_keeps_a_unicode_safe_tail() {
        let value = format!(
            "{}{}",
            "a".repeat(MAX_CODING_OUTPUT_PREVIEW_CHARS),
            "\u{1F9CA}tail"
        );
        let bounded = bounded_output_tail(&value);
        assert_eq!(bounded.chars().count(), MAX_CODING_OUTPUT_PREVIEW_CHARS);
        assert!(bounded.ends_with("\u{1F9CA}tail"));
    }

    #[test]
    fn coding_activity_history_is_bounded_and_serializes_for_the_frontend() {
        let mut session = test_coding_session();
        for index in 0..MAX_CODING_ACTIVITY + 5 {
            push_coding_activity(&mut session, "writing", format!("step-{index}"));
        }
        assert_eq!(session.activity.len(), MAX_CODING_ACTIVITY);
        assert_eq!(session.activity.first().unwrap().message, "step-5");

        let json = serde_json::to_value(&session).unwrap();
        assert_eq!(json["runtimeState"], "working");
        assert_eq!(json["currentFile"], "src/main.rs");
        assert!(json.get("runtime_state").is_none());
    }

    #[test]
    fn telegram_coding_progress_is_five_second_live_desktop_snapshot() {
        let mut session = test_coding_session();
        session.output_chars = 1_234;
        let progress = format_telegram_coding_progress(&session, 10_002);

        assert_eq!(TELEGRAM_CODING_PROGRESS_INTERVAL, Duration::from_secs(5));
        assert!(progress.starts_with("Coding agent live progress"));
        assert!(progress.contains("Status: Working"));
        assert!(progress.contains("Phase: Writing"));
        assert!(progress.contains("Current file: src/main.rs"));
        assert!(progress.contains("Files: 0/1 completed"));
        assert!(progress.contains("Current output: 1234 characters"));
        assert!(progress.contains("Desktop: Dedicated coding-agent desktop"));
        assert!(progress.contains("Elapsed: 10s"));
        assert!(!progress.contains(&session.workspace_path));
    }

    #[test]
    fn telegram_coding_status_describes_waiting_stopping_and_terminal_states() {
        let mut session = test_coding_session();
        session.runtime_state = CodingAgentRuntimeState::Waiting;
        session.phase = "queued".to_string();
        session.queue_position = 3;
        let waiting = format_telegram_coding_status(&session, 10_000);
        assert!(waiting.contains("Status: Waiting in the shared queue (position 3)"));
        assert!(waiting.contains("Phase: Waiting"));

        session.runtime_state = CodingAgentRuntimeState::Stopping;
        session.phase = "stopping".to_string();
        let stopping = format_telegram_coding_status(&session, 10_000);
        assert!(stopping.contains("Status: Stopping safely"));
        assert!(stopping.contains("completed atomic project passes stay intact"));

        session.runtime_state = CodingAgentRuntimeState::Completed;
        session.phase = "completed".to_string();
        session.files_changed = vec!["src/main.rs".to_string()];
        let completed = format_telegram_coding_status(&session, 10_000);
        assert!(completed.contains("Status: Completed"));
        assert!(completed.contains("Finished with 1 changed file."));

        session.runtime_state = CodingAgentRuntimeState::Unverified;
        session.phase = "unverified".to_string();
        let unverified = format_telegram_coding_status(&session, 10_000);
        assert!(unverified.contains("Status: Saved, not verified"));
        assert!(unverified.contains("did not execute project-controlled"));

        session.runtime_state = CodingAgentRuntimeState::Error;
        session.phase = "error".to_string();
        session.message = "The model stopped unexpectedly.".to_string();
        let error = format_telegram_coding_status(&session, 10_000);
        assert!(error.contains("Status: Error"));
        assert!(error.contains("The model stopped unexpectedly."));
    }

    #[test]
    fn telegram_progress_hides_absolute_current_file_paths() {
        let mut session = test_coding_session();
        session.current_file =
            Some("C:\\Users\\person\\private\\project\\src\\main.rs".to_string());
        let progress = format_telegram_coding_progress(&session, 5_000);
        assert!(progress.contains("Current file: main.rs"));
        assert!(!progress.contains("Users"));
        assert!(!progress.contains("private"));
    }

    #[test]
    fn telegram_workspace_redaction_handles_windows_path_variants() {
        let workspace = r"C:\Users\Person\AppData\Local\GreenCube\coding-agents\one";
        for leaked in [
            workspace.to_string(),
            workspace.to_ascii_lowercase(),
            workspace.replace('\\', "/"),
            format!(r"\\?\{workspace}\src\main.rs"),
        ] {
            let safe =
                redact_coding_workspace(&format!("Generation failed inside {leaked}"), workspace);
            assert!(safe.contains("the dedicated coding-agent desktop"));
            assert!(!safe.to_ascii_lowercase().contains("users"));
            assert!(!safe.to_ascii_lowercase().contains("appdata"));
        }
    }

    #[test]
    fn telegram_progress_shows_verification_without_logs_or_commands() {
        let mut session = test_coding_session();
        session.phase = "verification".to_string();
        session.current_file = None;
        session.verification_checks = vec![CodingAgentVerificationCheck {
            cycle: 2,
            max_cycles: 3,
            task: "test".to_string(),
            command: "cargo test --manifest-path C:\\private\\Cargo.toml".to_string(),
            state: "running".to_string(),
            code: None,
            log_tail: "SECRET_TOKEN=do-not-send".to_string(),
            output_chars: 24,
            duration_ms: None,
        }];

        let progress = format_telegram_coding_progress(&session, 5_000);
        assert!(progress.contains("Phase: Verifying"));
        assert!(progress.contains("Verification: 2/3 · test · running"));
        assert!(!progress.contains("Cargo.toml"));
        assert!(!progress.contains("SECRET_TOKEN"));
        assert!(!progress.contains("private"));
    }

    #[test]
    fn committed_verification_outcomes_map_to_truthful_runtime_states() {
        let mut result = crate::pro_code::ProjectGenerationResult {
            files_changed: vec!["src/main.rs".to_string()],
            last_file_name: "src/main.rs".to_string(),
            last_content: "fn main() {}".to_string(),
            plan: Vec::new(),
            pending_review: None,
            plan_explanation: None,
            verification: Some(crate::pro_code::ProjectVerificationSummary {
                state: crate::pro_code::ProjectVerificationState::Failed,
                cycles: 3,
                repairs: 2,
                task: Some("test".to_string()),
                message: "Tests still fail; the saved project remains available.".to_string(),
            }),
        };
        assert_eq!(
            coding_agent_result_state(&result),
            CodingAgentRuntimeState::Error
        );
        let failed = coding_agent_verification_text(&result);
        assert!(failed.contains("3 cycles"));
        assert!(failed.contains("last task: test"));
        assert!(failed.contains("saved project remains available"));

        result.verification.as_mut().unwrap().state =
            crate::pro_code::ProjectVerificationState::Stopped;
        assert_eq!(
            coding_agent_result_state(&result),
            CodingAgentRuntimeState::Stopped
        );

        result.verification.as_mut().unwrap().state =
            crate::pro_code::ProjectVerificationState::Passed;
        assert_eq!(
            coding_agent_result_state(&result),
            CodingAgentRuntimeState::Completed
        );

        result.verification.as_mut().unwrap().state =
            crate::pro_code::ProjectVerificationState::Skipped;
        assert_eq!(
            coding_agent_result_state(&result),
            CodingAgentRuntimeState::Unverified
        );
    }
}
