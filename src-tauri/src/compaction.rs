//! Smart, threshold-based conversation compaction and live context-window telemetry.
//!
//! Design goals:
//! - **Zero overhead below 80%**: at 0%–79% fill of THIS machine's live flexible
//!   context window (which scales dynamically with free RAM / VRAM), every turn
//!   stays 100% verbatim and KV prefix caching works untouched.
//! - **Automatic safety at ≥80%**: once active history + existing summary + incoming
//!   prompt reaches 80% of the live window, older messages are folded into a
//!   structured, same-language summary while keeping the newest turns verbatim.
//! - **Manual compaction on demand**: the user can compact at any time from the
//!   always-visible context meter in the composer bar (provided enough turns exist).
//! - **Window-safe chunking & fallback**: large backlogs on tight 4K–8K windows are
//!   folded in bounded chunks so the compaction prompt itself never overflows, and
//!   an extractive fallback preserves key facts if the local model returns empty.

use serde::Serialize;

use crate::db::{ConversationContextSummary, StoredMessage};

/// Automatic pre-turn compaction is kept off until a dedicated compaction PR
/// demonstrates clearly better multi-topic recall than plain window trimming.
/// The context meter and manual compact action stay active.
pub const AUTO_COMPACTION_ENABLED: bool = false;

/// Auto-compaction threshold as a percentage of the live context window.
pub const AUTO_COMPACT_THRESHOLD_PERCENT: u8 = 80;

/// Conservative characters-per-token estimate (matches `commands.rs`).
pub const CHARS_PER_TOKEN: usize = 3;

/// Baseline prompt overhead (system instructions + chat template markup) for an active chat.
pub const SYSTEM_OVERHEAD_TOKENS: usize = 900;

/// Minimum number of older messages required before compaction is worthwhile.
pub const MIN_MESSAGES_TO_FOLD: usize = 2;

/// Minimum number of newest messages always preserved verbatim.
pub const MIN_MESSAGES_TO_KEEP: usize = 2;

/// Maximum summary length stored/injected on normal windows (> 4K).
pub const SUMMARY_MAX_CHARS_NORMAL: usize = 4_800;

/// Maximum summary length on very tight windows (<= 4K).
pub const SUMMARY_MAX_CHARS_COMPACT: usize = 2_400;

/// Maximum tokens generated per compaction step on normal windows (> 4K).
pub const SUMMARY_MAX_TOKENS_NORMAL: u32 = 640;

/// Maximum tokens generated per compaction step on very tight windows (<= 4K).
pub const SUMMARY_MAX_TOKENS_COMPACT: u32 = 360;

/// Per-message character cap inside a compaction chunk on normal windows.
const MESSAGE_MAX_CHARS_NORMAL: usize = 2_400;

/// Per-message character cap inside a compaction chunk on tight windows (<= 8K).
const MESSAGE_MAX_CHARS_TIGHT: usize = 1_200;

/// Live context-window usage snapshot sent to the UI.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ContextStatus {
    pub used_tokens: usize,
    pub context_window: u32,
    pub fill_percent: u8,
    pub auto_compact_threshold_percent: Option<u8>,
    pub total_messages: usize,
    pub active_messages: usize,
    pub compacted_messages: usize,
    pub has_summary: bool,
    pub can_compact: bool,
    pub summary_preview: Option<String>,
}

/// Payload emitted on `"chat-compacted"` after auto or manual compaction succeeds.
#[derive(Debug, Clone, Serialize)]
pub struct CompactedEvent {
    pub conversation_id: String,
    pub automatic: bool,
    pub compacted_messages: usize,
    pub status: ContextStatus,
}

/// Whether compaction was triggered automatically by the threshold or manually by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactMode {
    Auto,
    Manual,
}

/// A window-safe execution plan for folding older messages into the rolling summary.
#[derive(Debug, Clone)]
pub struct CompactionPlan {
    /// Bounded chunks of cleaned messages to fold sequentially into the rolling summary.
    pub chunks: Vec<Vec<StoredMessage>>,
    /// Highest message ID folded by this plan (persisted as `summarized_through_message_id`).
    pub through_message_id: i64,
    /// Number of messages folded into the summary by this plan.
    pub folded_count: usize,
    /// Index in the input `active_messages` slice where the kept verbatim tail begins.
    pub keep_from_index: usize,
    /// Output token limit sized for this context window.
    pub max_output_tokens: u32,
    /// Output character limit sized for this context window.
    pub max_summary_chars: usize,
}

/// Returns `(max_output_tokens, max_summary_chars)` appropriate for `context_window`.
pub fn summary_limits_for_window(context_window: u32) -> (u32, usize) {
    if context_window <= 4_096 {
        (SUMMARY_MAX_TOKENS_COMPACT, SUMMARY_MAX_CHARS_COMPACT)
    } else {
        (SUMMARY_MAX_TOKENS_NORMAL, SUMMARY_MAX_CHARS_NORMAL)
    }
}

/// Strips `<think>...</think>` blocks and condenses bulky `<greencube_artifact>` /
/// `<greencube_webpage>` blocks into concise one-line notes so token counting and
/// compaction read the conversation the same way the engine does.
pub fn clean_message_for_compaction(content: &str) -> String {
    let without_think = strip_thinking_blocks(content);
    let condensed = condense_embedded_cards(&without_think);
    let mut out = String::with_capacity(condensed.len());
    let mut prev_blank = false;
    for raw_line in condensed.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            if !out.is_empty() && !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;
        if !out.is_empty() {
            out.push('\n');
        }
        for ch in line.chars() {
            if !ch.is_control() || ch == '\t' {
                out.push(ch);
            }
        }
    }
    out.trim().to_string()
}

fn strip_thinking_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<think>") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + "<think>".len()..];
        if let Some(end) = after_open.find("</think>") {
            rest = &after_open[end + "</think>".len()..];
        } else {
            // Unclosed think block at the end: drop it.
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn condense_embedded_cards(text: &str) -> String {
    let after_artifacts = replace_tagged_blocks(text, "<greencube_artifact", "</greencube_artifact>", |body| {
        summarize_card_tag("Card", body)
    });
    replace_tagged_blocks(&after_artifacts, "<greencube_webpage", "</greencube_webpage>", |body| {
        summarize_card_tag("Web page", body)
    })
}

fn replace_tagged_blocks<F>(text: &str, open_prefix: &str, close_tag: &str, describe: F) -> String
where
    F: Fn(&str) -> String,
{
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open_idx) = rest.find(open_prefix) {
        out.push_str(&rest[..open_idx]);
        let after_prefix = &rest[open_idx + open_prefix.len()..];
        let Some(tag_end) = after_prefix.find('>') else {
            out.push_str(&rest[open_idx..]);
            return out;
        };
        let body_start = &after_prefix[tag_end + 1..];
        if let Some(close_idx) = body_start.find(close_tag) {
            let body = &body_start[..close_idx];
            if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(&describe(body));
            rest = &body_start[close_idx + close_tag.len()..];
        } else {
            // Unclosed block: still condense instead of dumping raw JSON/HTML.
            if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(&describe(body_start));
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn summarize_card_tag(default_label: &str, body: &str) -> String {
    let trimmed = body.trim();
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(trimmed) {
        let kind = json
            .get("type")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let title = json
            .get("title")
            .and_then(|v| v.as_str())
            .or_else(|| json.get("topic").and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty());
        return match (kind, title) {
            (Some(k), Some(t)) => format!("[{default_label}: {k} \"{}\"]", truncate_chars(t, 80)),
            (Some(k), None) => format!("[{default_label}: {k}]"),
            (None, Some(t)) => format!("[{default_label}: \"{}\"]", truncate_chars(t, 80)),
            (None, None) => format!("[{default_label}]"),
        };
    }
    // HTML webpage: look for <title>...</title>
    let lower = trimmed.to_ascii_lowercase();
    if let Some(s) = lower.find("<title>") {
        let after = &trimmed[s + 7..];
        if let Some(e) = lower[s + 7..].find("</title>") {
            let title = after[..e].trim();
            if !title.is_empty() {
                return format!("[{default_label}: \"{}\"]", truncate_chars(title, 80));
            }
        }
    }
    format!("[{default_label}]")
}

/// Estimates token count for a string using the conservative chars-per-token ratio.
pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    if chars == 0 {
        0
    } else {
        chars.div_ceil(CHARS_PER_TOKEN)
    }
}

/// Estimates the active token footprint for a conversation's summary + unsummarized messages.
pub fn estimate_active_tokens(
    summary: Option<&str>,
    active_messages: &[StoredMessage],
    extra_prompt_tokens: usize,
) -> usize {
    let has_summary = summary.is_some_and(|s| !s.trim().is_empty());
    if active_messages.is_empty() && !has_summary && extra_prompt_tokens == 0 {
        return 0;
    }
    let mut total = SYSTEM_OVERHEAD_TOKENS + extra_prompt_tokens;
    if let Some(s) = summary {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            total += estimate_tokens(trimmed) + 32;
        }
    }
    for msg in active_messages {
        let cleaned = clean_message_for_compaction(&msg.content);
        // ~12 tokens per turn for chat template role header/footer markers.
        total += estimate_tokens(&cleaned) + 12;
    }
    total
}

/// Computes percentage fill clamped to `0..=100`.
pub fn fill_percent_for(used_tokens: usize, context_window: u32) -> u8 {
    if context_window == 0 || used_tokens == 0 {
        return 0;
    }
    let pct = (used_tokens as u128 * 100) / (context_window as u128);
    pct.min(100) as u8
}

/// Computes a full `ContextStatus` snapshot for UI display and compaction checks.
pub fn build_context_status(
    all_messages: &[StoredMessage],
    summary: Option<&ConversationContextSummary>,
    context_window: u32,
) -> ContextStatus {
    let (active_messages, has_summary, summary_text, summary_preview) = match summary {
        Some(s) if !s.summary.trim().is_empty() => {
            let active: Vec<&StoredMessage> = all_messages
                .iter()
                .filter(|m| m.id > s.summarized_through_message_id)
                .collect();
            let preview = truncate_chars(s.summary.trim(), 220);
            (active, true, Some(s.summary.as_str()), Some(preview))
        }
        _ => (all_messages.iter().collect(), false, None, None),
    };

    let active_owned: Vec<StoredMessage> = active_messages.into_iter().cloned().collect();
    let total_messages = all_messages.len();
    let active_count = active_owned.len();
    let compacted_messages = total_messages.saturating_sub(active_count);
    let used_tokens = estimate_active_tokens(summary_text, &active_owned, 0);
    let fill_percent = fill_percent_for(used_tokens, context_window);
    let can_compact = plan_compaction(
        &active_owned,
        summary_text,
        context_window,
        0,
        CompactMode::Manual,
    )
    .is_some();

    ContextStatus {
        used_tokens,
        context_window,
        fill_percent,
        auto_compact_threshold_percent: AUTO_COMPACTION_ENABLED
            .then_some(AUTO_COMPACT_THRESHOLD_PERCENT),
        total_messages,
        active_messages: active_count,
        compacted_messages,
        has_summary,
        can_compact,
        summary_preview,
    }
}

/// Plans how to fold older messages into the rolling summary while keeping the newest
/// turns verbatim. Returns `None` if compaction is not needed (in `Auto` mode below 80%)
/// or if there are too few active messages to safely split.
pub fn plan_compaction(
    active_messages: &[StoredMessage],
    existing_summary: Option<&str>,
    context_window: u32,
    extra_prompt_tokens: usize,
    mode: CompactMode,
) -> Option<CompactionPlan> {
    if context_window == 0 || active_messages.len() < MIN_MESSAGES_TO_FOLD + MIN_MESSAGES_TO_KEEP {
        return None;
    }

    let used_tokens = estimate_active_tokens(existing_summary, active_messages, extra_prompt_tokens);
    let fill_pct = fill_percent_for(used_tokens, context_window);
    if mode == CompactMode::Auto && fill_pct < AUTO_COMPACT_THRESHOLD_PERCENT {
        return None;
    }

    // Choose how many recent messages to preserve verbatim.
    // On comfortable windows (> 8K) keep up to 6 messages (3 exchanges).
    // On tight windows (<= 8K) keep up to 4 messages (2 exchanges).
    // If the chat hit >=80% with only 4–7 huge messages (e.g. long pasted docs),
    // gracefully shrink kept tail down to MIN_MESSAGES_TO_KEEP so we can still fold!
    let preferred_keep = if context_window <= 8_192 { 4 } else { 6 };
    let max_possible_keep = active_messages.len().saturating_sub(MIN_MESSAGES_TO_FOLD);
    let mut keep_count = preferred_keep.min(max_possible_keep).max(MIN_MESSAGES_TO_KEEP);
    let mut split_at = active_messages.len().saturating_sub(keep_count);

    // Align the kept tail so it starts on a `user` turn whenever possible (avoids
    // leaving an orphaned assistant reply at the front of raw recent history).
    if split_at < active_messages.len() && active_messages[split_at].role != "user" {
        if split_at + 1 <= active_messages.len().saturating_sub(MIN_MESSAGES_TO_KEEP)
            && active_messages[split_at + 1].role == "user"
        {
            split_at += 1;
            keep_count = active_messages.len() - split_at;
        } else if split_at > MIN_MESSAGES_TO_FOLD
            && active_messages[split_at - 1].role == "user"
        {
            split_at -= 1;
            keep_count = active_messages.len() - split_at;
        }
    }

    if split_at < MIN_MESSAGES_TO_FOLD || keep_count < MIN_MESSAGES_TO_KEEP {
        return None;
    }

    let to_fold = &active_messages[..split_at];
    let through_message_id = to_fold.last()?.id;
    let (max_output_tokens, max_summary_chars) = summary_limits_for_window(context_window);
    let chunks = split_into_window_safe_chunks(to_fold, context_window);
    if chunks.is_empty() {
        return None;
    }

    Some(CompactionPlan {
        chunks,
        through_message_id,
        folded_count: to_fold.len(),
        keep_from_index: split_at,
        max_output_tokens,
        max_summary_chars,
    })
}

/// Splits messages into chunks sized to fit safely inside ~45% of `context_window`
/// (leaving room for instructions, the running summary, and output generation).
fn split_into_window_safe_chunks(
    messages: &[StoredMessage],
    context_window: u32,
) -> Vec<Vec<StoredMessage>> {
    let per_msg_cap = if context_window <= 8_192 {
        MESSAGE_MAX_CHARS_TIGHT
    } else {
        MESSAGE_MAX_CHARS_NORMAL
    };

    // Reserve room for instructions + existing summary + generated summary.
    let chunk_token_budget = ((context_window as usize) * 45 / 100)
        .saturating_sub(1_100)
        .max(600);
    let chunk_char_budget = (chunk_token_budget * CHARS_PER_TOKEN).max(1_800);

    let mut chunks: Vec<Vec<StoredMessage>> = Vec::new();
    let mut current: Vec<StoredMessage> = Vec::new();
    let mut current_chars: usize = 0;

    for msg in messages {
        let cleaned = clean_message_for_compaction(&msg.content);
        if cleaned.is_empty() {
            continue;
        }
        let capped = cap_middle_chars(&cleaned, per_msg_cap);
        let line_chars = capped.chars().count() + 16;

        if !current.is_empty() && current_chars + line_chars > chunk_char_budget {
            chunks.push(current);
            current = Vec::new();
            current_chars = 0;
        }
        current_chars += line_chars;
        current.push(StoredMessage {
            id: msg.id,
            role: msg.role.clone(),
            content: capped,
        });
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// Formats a chunk of cleaned messages into a compact transcript block.
pub fn format_chunk_transcript(messages: &[StoredMessage]) -> String {
    let mut out = String::new();
    for msg in messages {
        let speaker = if msg.role == "assistant" {
            "Assistant"
        } else {
            "User"
        };
        let cleaned = clean_message_for_compaction(&msg.content);
        if cleaned.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(speaker);
        out.push_str(": ");
        out.push_str(&cleaned);
    }
    out
}

/// Builds the model-agnostic compaction instruction for a single chunk.
/// Designed for `generate_instruction_no_think` (direct output, zero chain-of-thought).
pub fn build_compaction_instruction(
    existing_summary: Option<&str>,
    chunk: &[StoredMessage],
    max_summary_chars: usize,
) -> String {
    let transcript = format_chunk_transcript(chunk);
    let mut instruction = format!(
        "Compact the conversation history below into a concise, high-accuracy memory summary \
         so the assistant keeps remembering every important detail in later turns.\n\n\
         Rules:\n\
         - Write in the SAME LANGUAGE the user is speaking in the conversation.\n\
         - Preserve exact names, numbers, dates, prices, formulas, file paths, code/API identifiers, constraints, and user preferences.\n\
         - Record key decisions reached, answers or artifacts/cards already created, and any corrections the user made.\n\
         - Note open questions or unfinished tasks the user is still working on.\n\
         - Never invent facts not present in the summary or messages.\n\
         - Output ONLY the compact bulleted summary (no preamble, no closing remarks, max ~{max_summary_chars} characters).\n\n\
         Format with short sections (translated into the conversation's language):\n\
         - Topic & goal\n\
         - Key facts & exact details\n\
         - Decisions & work done\n\
         - Open threads"
    );

    if let Some(prev) = existing_summary.map(str::trim).filter(|s| !s.is_empty()) {
        instruction.push_str("\n\nPrevious summary to update and merge:\n");
        instruction.push_str(&truncate_chars(prev, max_summary_chars));
    }

    instruction.push_str("\n\nOlder messages to fold in:\n");
    instruction.push_str(&transcript);
    instruction
}

/// Cleans model-generated summary output, stripping `<think>` blocks, code fences,
/// and chatty lead-in lines. Returns `None` if the output is empty or unusable.
pub fn clean_summary_output(raw: &str, max_chars: usize) -> Option<String> {
    let no_think = strip_thinking_blocks(raw);
    let mut text = no_think.trim();

    // Unwrap a single outer markdown fence if the model wrapped the summary in ```...```.
    if text.starts_with("```") {
        if let Some(first_nl) = text.find('\n') {
            let after_open = &text[first_nl + 1..];
            if let Some(stripped) = after_open.trim_end().strip_suffix("```") {
                text = stripped.trim();
            }
        }
    }

    // Strip a chatty first line like "Here is the updated summary:" or "Resumen actualizado:".
    let mut lines: Vec<&str> = text.lines().collect();
    if let Some(first) = lines.first() {
        let lower = first.trim().to_ascii_lowercase();
        let is_preamble = lower.ends_with(':')
            && (lower.starts_with("here is")
                || lower.starts_with("here's")
                || lower.starts_with("updated summary")
                || lower.starts_with("conversation summary")
                || lower.starts_with("summary")
                || lower.starts_with("resumen")
                || lower.starts_with("résumé")
                || lower.starts_with("zusammenfassung"));
        if is_preamble && lines.len() > 1 {
            lines.remove(0);
        }
    }

    let cleaned = lines.join("\n").trim().to_string();
    if cleaned.chars().count() < 20 {
        return None;
    }
    Some(truncate_chars(&cleaned, max_chars))
}

/// Deterministic extractive fallback used only if local model generation fails or
/// returns empty/garbage during compaction, ensuring memory is never silently lost.
pub fn extractive_fallback_summary(
    existing_summary: Option<&str>,
    messages: &[StoredMessage],
    max_chars: usize,
) -> String {
    let mut out = String::new();
    if let Some(prev) = existing_summary.map(str::trim).filter(|s| !s.is_empty()) {
        // Reserve roughly half the budget for prior compacted context.
        out.push_str(&truncate_chars(prev, max_chars / 2));
    }

    let per_msg_budget = if messages.is_empty() {
        160
    } else {
        ((max_chars / 2) / messages.len().max(1)).clamp(90, 260)
    };

    for msg in messages {
        let cleaned = clean_message_for_compaction(&msg.content);
        if cleaned.is_empty() {
            continue;
        }
        let one_line: String = cleaned
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let speaker = if msg.role == "assistant" {
            "Assistant"
        } else {
            "User"
        };
        let snippet = truncate_chars(&one_line, per_msg_budget);
        let entry = format!("- {speaker}: {snippet}");
        if !out.is_empty() {
            if out.chars().count() + entry.chars().count() + 1 > max_chars {
                break;
            }
            out.push('\n');
        }
        out.push_str(&entry);
    }

    truncate_chars(out.trim(), max_chars)
}

/// Truncates `text` to at most `max_chars` Unicode scalar values on a clean boundary.
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut cut: String = text.chars().take(max_chars - 1).collect();
    if let Some(last_space) = cut.rfind(|c: char| c.is_whitespace()) {
        if last_space > cut.len() * 3 / 4 {
            cut.truncate(last_space);
        }
    }
    cut = cut.trim_end().to_string();
    cut.push('…');
    cut
}

/// Keeps both the beginning and ending of a very long single message so key opening
/// context and final conclusions both survive inside a bounded chunk.
fn cap_middle_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let marker = "\n[…]\n";
    let avail = max_chars.saturating_sub(marker.chars().count());
    let head_len = avail * 2 / 3;
    let tail_len = avail.saturating_sub(head_len);
    let head: String = text.chars().take(head_len).collect();
    let tail: String = text
        .chars()
        .skip(count.saturating_sub(tail_len))
        .collect();
    format!("{}{marker}{}", head.trim_end(), tail.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: i64, role: &str, content: &str) -> StoredMessage {
        StoredMessage {
            id,
            role: role.to_string(),
            content: content.to_string(),
        }
    }

    #[test]
    fn empty_conversation_reports_zero_usage_and_cannot_compact() {
        let status = build_context_status(&[], None, 65_536);
        assert_eq!(status.used_tokens, 0);
        assert_eq!(status.fill_percent, 0);
        assert_eq!(status.context_window, 65_536);
        assert_eq!(
            status.auto_compact_threshold_percent,
            AUTO_COMPACTION_ENABLED.then_some(AUTO_COMPACT_THRESHOLD_PERCENT)
        );
        assert!(!status.has_summary);
        assert!(!status.can_compact);
        assert_eq!(status.total_messages, 0);
    }

    #[test]
    fn auto_compact_stays_off_below_eighty_percent_even_with_many_short_messages() {
        // 24 short turns on a 64K window are nowhere near 80% — must stay 100% verbatim!
        let messages: Vec<StoredMessage> = (1..=24)
            .map(|i| {
                msg(
                    i,
                    if i % 2 == 1 { "user" } else { "assistant" },
                    "Short message discussing normal algebra step x = 42.",
                )
            })
            .collect();
        let status = build_context_status(&messages, None, 65_536);
        assert!(status.fill_percent < 15, "fill was {}%", status.fill_percent);
        assert!(
            plan_compaction(&messages, None, 65_536, 100, CompactMode::Auto).is_none(),
            "auto-compact must NOT run below 80%"
        );
        // Manual compaction IS allowed on demand.
        assert!(status.can_compact);
        let manual = plan_compaction(&messages, None, 65_536, 0, CompactMode::Manual)
            .expect("manual compact should plan cleanly");
        assert_eq!(manual.folded_count, 18); // 24 - 6 recent kept
        assert_eq!(manual.through_message_id, 18);
        assert_eq!(manual.keep_from_index, 18);
    }

    #[test]
    fn auto_compact_triggers_at_eighty_percent_even_with_few_large_messages() {
        // 4 huge messages filling >80% of an 8K window (e.g. pasted PDF excerpts).
        let big = "Detailed financial projection for Q4 2026: revenue €142,500, margin 34%. ".repeat(75);
        let messages = vec![
            msg(1, "user", &big),
            msg(2, "assistant", &big),
            msg(3, "user", &big),
            msg(4, "assistant", &big),
        ];
        let plan = plan_compaction(&messages, None, 8_192, 400, CompactMode::Auto)
            .expect("auto-compact must trigger when 4 large messages exceed 80% of 8K window");
        assert_eq!(plan.folded_count, 2);
        assert_eq!(plan.through_message_id, 2);
        assert_eq!(plan.keep_from_index, 2);
        // Must preserve newest exchange (messages 3 and 4) starting on a user turn.
        assert_eq!(messages[plan.keep_from_index].role, "user");
    }

    #[test]
    fn flexible_window_scales_threshold_per_machine() {
        // Same ~7,500-token chat: over 80% on an 8K low-RAM laptop, but only ~11% on a 64K PC!
        let medium = "Analysis of sensor telemetry batch 0x4F2A with 120Hz sampling. ".repeat(40);
        let messages: Vec<StoredMessage> = (1..=8)
            .map(|i| msg(i, if i % 2 == 1 { "user" } else { "assistant" }, &medium))
            .collect();

        let tight_plan = plan_compaction(&messages, None, 8_192, 200, CompactMode::Auto);
        assert!(tight_plan.is_some(), "should auto-compact on tight 8K window");

        let roomy_plan = plan_compaction(&messages, None, 65_536, 200, CompactMode::Auto);
        assert!(roomy_plan.is_none(), "must NOT auto-compact on roomy 64K window");
    }

    #[test]
    fn chunking_prevents_prompt_overflow_on_tight_4k_window() {
        let body = "Important meeting note item with budget $12,400 and deadline 15 May. ".repeat(30);
        let messages: Vec<StoredMessage> = (1..=20)
            .map(|i| msg(i, if i % 2 == 1 { "user" } else { "assistant" }, &body))
            .collect();
        let plan = plan_compaction(&messages, None, 4_096, 0, CompactMode::Manual)
            .expect("plan should succeed on 4K window");
        assert!(
            plan.chunks.len() >= 2,
            "expected multi-chunk folding on 4K window, got {} chunk(s)",
            plan.chunks.len()
        );
        assert_eq!(plan.max_output_tokens, SUMMARY_MAX_TOKENS_COMPACT);
        assert_eq!(plan.max_summary_chars, SUMMARY_MAX_CHARS_COMPACT);
        for chunk in &plan.chunks {
            let instr = build_compaction_instruction(None, chunk, plan.max_summary_chars);
            let instr_tokens = estimate_tokens(&instr);
            assert!(
                instr_tokens < 3_000,
                "single compaction chunk prompt too large for 4K window: {instr_tokens} tok"
            );
        }
    }

    #[test]
    fn clean_message_strips_thinking_and_condenses_cards() {
        let raw = "<think>internal chain of thought that should vanish</think>\
                   Here is your deck:\n\
                   <greencube_artifact>{\"type\":\"slides\",\"title\":\"Volcanes de Canarias\",\"slides\":[1,2,3]}</greencube_artifact>";
        let cleaned = clean_message_for_compaction(raw);
        assert!(!cleaned.contains("internal chain of thought"));
        assert!(!cleaned.contains("\"slides\":[1,2,3]"));
        assert!(cleaned.contains("[Card: slides \"Volcanes de Canarias\"]"));
        assert!(cleaned.contains("Here is your deck:"));
    }

    #[test]
    fn clean_summary_output_strips_preamble_fences_and_think() {
        let raw = "<think>drafting</think>\n```markdown\nHere is the updated summary:\n- Topic & goal: Build GreenCube 0.1.56\n- Key facts: Q4_K_XL is 4.22 GB\n```";
        let cleaned = clean_summary_output(raw, 4_800).expect("should keep valid summary");
        assert!(!cleaned.contains("drafting"));
        assert!(!cleaned.contains("Here is the updated summary:"));
        assert!(!cleaned.contains("```"));
        assert!(cleaned.starts_with("- Topic & goal: Build GreenCube 0.1.56"));
    }

    #[test]
    fn clean_summary_output_rejects_empty_or_tiny_garbage() {
        assert!(clean_summary_output("<think>only thoughts</think>", 4_800).is_none());
        assert!(clean_summary_output("OK.", 4_800).is_none());
    }

    #[test]
    fn extractive_fallback_preserves_prior_summary_and_new_facts() {
        let prev = "- Topic: Spanish history exam on 23F.";
        let new_msgs = vec![
            msg(10, "user", "Remember the exam date is May 14 and I need 6 slides."),
            msg(11, "assistant", "Got it, May 14 exam with a 6-slide outline."),
        ];
        let fallback = extractive_fallback_summary(Some(prev), &new_msgs, 2_000);
        assert!(fallback.contains("23F"));
        assert!(fallback.contains("May 14"));
        assert!(fallback.contains("6 slides"));
    }

    #[test]
    fn status_counts_compacted_vs_active_messages_correctly() {
        let messages: Vec<StoredMessage> = (1..=10)
            .map(|i| msg(i, if i % 2 == 1 { "user" } else { "assistant" }, "Hello world"))
            .collect();
        let summary = ConversationContextSummary {
            summary: "- Topic & goal: Testing compaction memory.".to_string(),
            summarized_through_message_id: 6,
            updated_at: 1_700_000_000,
        };
        let status = build_context_status(&messages, Some(&summary), 32_768);
        assert!(status.has_summary);
        assert_eq!(status.total_messages, 10);
        assert_eq!(status.compacted_messages, 6);
        assert_eq!(status.active_messages, 4);
        assert!(status.can_compact);
        assert!(status.summary_preview.as_deref().unwrap().contains("Testing compaction"));
    }
}
