//! Verified post-run delivery for Workbench automations.
//!
//! The model only generates a result. This module performs the destination
//! selected by the person when the automation was saved, and reports failure
//! separately so a generated answer can never be mistaken for a delivered one.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::commands::AppState;

const MAX_DELIVERY_CHARS: usize = 50_000;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationReadinessRequest {
    pub category: String,
    pub prompt: String,
    pub output: String,
    pub delivery_agent_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationReadiness {
    pub ready: bool,
    pub requires_online: bool,
    pub message: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationDeliveryRequest {
    pub output: String,
    pub delivery_agent_id: Option<String>,
    pub automation_name: String,
    pub result: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationDeliveryResult {
    pub channel: String,
    pub destination: String,
    pub detail: String,
}

fn inferred_task_category<'a>(category: &'a str, prompt: &str) -> &'a str {
    if category != "custom" {
        return category;
    }
    let prompt = prompt.to_ascii_lowercase();
    if prompt.contains("gmail") || prompt.contains("inbox") {
        "gmail"
    } else if prompt.contains("calendar") {
        "calendar"
    } else if prompt.contains("github") || prompt.contains("pull request") {
        "github"
    } else if prompt.contains("notion") {
        "notion"
    } else if prompt.contains("dropbox") {
        "dropbox"
    } else if [
        "search online",
        "live search",
        "web search",
        "latest news",
        "current weather",
        "weather forecast",
        "current price",
        "today's price",
    ]
    .iter()
    .any(|marker| prompt.contains(marker))
    {
        "web"
    } else {
        category
    }
}

fn task_requires_online(category: &str) -> bool {
    matches!(
        category,
        "gmail" | "calendar" | "github" | "notion" | "dropbox" | "web"
    )
}

fn output_requires_online(output: &str) -> bool {
    matches!(output, "email" | "telegram" | "whatsapp" | "notion")
}

fn bounded_result(result: &str) -> Result<String, String> {
    let result = result.trim();
    if result.is_empty() {
        return Err("The automation completed without a result to deliver.".to_string());
    }
    if result.chars().count() <= MAX_DELIVERY_CHARS {
        return Ok(result.to_string());
    }
    let mut bounded = result.chars().take(MAX_DELIVERY_CHARS).collect::<String>();
    bounded.push_str("\n\n[Result truncated by GreenCube for safe delivery.]");
    Ok(bounded)
}

fn safe_file_stem(value: &str) -> String {
    let stem = value
        .trim()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '-'
            }
        })
        .collect::<String>();
    let compact = stem
        .split('-')
        .filter(|part| !part.is_empty())
        .take(10)
        .collect::<Vec<_>>()
        .join("-");
    let compact = compact.chars().take(72).collect::<String>();
    if compact.is_empty() {
        "automation-result".to_string()
    } else {
        compact
    }
}

fn file_delivery_directory(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .document_dir()
        .map_err(|error| format!("Could not find the Documents folder: {error}"))?
        .join("GreenCube Automations"))
}

fn deliver_to_file(app: &AppHandle, automation_name: &str, result: &str) -> Result<String, String> {
    let directory = file_delivery_directory(app)?;
    std::fs::create_dir_all(&directory).map_err(|error| {
        format!(
            "Could not create the automation results folder '{}': {error}",
            directory.display()
        )
    })?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let path = directory.join(format!(
        "{}-{timestamp}.md",
        safe_file_stem(automation_name)
    ));
    let contents = format!("# {}\n\n{}\n", automation_name.trim(), result.trim());
    std::fs::write(&path, contents)
        .map_err(|error| format!("Could not save '{}': {error}", path.display()))?;
    Ok(path.to_string_lossy().into_owned())
}

fn readiness_error(
    state: &AppState,
    app: &AppHandle,
    request: &AutomationReadinessRequest,
) -> Option<String> {
    let task_category = inferred_task_category(&request.category, &request.prompt);
    if let Err(error) = crate::commands::automation_connector_readiness(&state.db, task_category) {
        return Some(error);
    }

    match request.output.as_str() {
        "chat" => None,
        "telegram" => crate::channel_agents::prepare_telegram_automation_delivery(
            state,
            request.delivery_agent_id.as_deref(),
        )
        .err(),
        "whatsapp" => crate::whatsapp::prepare_whatsapp_automation_delivery(
            state,
            request.delivery_agent_id.as_deref(),
        )
        .err(),
        "email" => crate::commands::automation_email_readiness(&state.db)
            .err(),
        "notion" => crate::commands::automation_notion_readiness(&state.db)
            .err(),
        "file" => file_delivery_directory(app).err(),
        _ => Some(
            "This automation has an unknown result destination. Edit it and choose a destination again."
                .to_string(),
        ),
    }
}

#[tauri::command]
pub fn check_automation_readiness(
    request: AutomationReadinessRequest,
    state: State<AppState>,
    app: AppHandle,
) -> AutomationReadiness {
    let task_category = inferred_task_category(&request.category, &request.prompt);
    let requires_online = task_requires_online(task_category)
        || output_requires_online(&request.output)
        || crate::commands::automation_prompt_requires_online(&request.prompt);
    match readiness_error(&state, &app, &request) {
        Some(message) => AutomationReadiness {
            ready: false,
            requires_online,
            message,
        },
        None => AutomationReadiness {
            ready: true,
            requires_online,
            message: "Automation is ready.".to_string(),
        },
    }
}

#[tauri::command]
pub async fn deliver_automation_output(
    request: AutomationDeliveryRequest,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<AutomationDeliveryResult, String> {
    let result = bounded_result(&request.result)?;
    let name = request.automation_name.trim().to_string();
    if name.is_empty() {
        return Err("The automation name is missing.".to_string());
    }

    match request.output.as_str() {
        "chat" => Ok(AutomationDeliveryResult {
            channel: "chat".to_string(),
            destination: "GreenCube chat".to_string(),
            detail: "Result kept in GreenCube chat.".to_string(),
        }),
        "telegram" => {
            let target = crate::channel_agents::prepare_telegram_automation_delivery(
                &state,
                request.delivery_agent_id.as_deref(),
            )?;
            let destination = tauri::async_runtime::spawn_blocking(move || {
                crate::channel_agents::deliver_telegram_automation_output(target, &name, &result)
            })
            .await
            .map_err(|_| "Telegram delivery stopped unexpectedly.".to_string())??;
            Ok(AutomationDeliveryResult {
                channel: "telegram".to_string(),
                destination: destination.clone(),
                detail: format!("Result sent to {destination}."),
            })
        }
        "whatsapp" => {
            let target = crate::whatsapp::prepare_whatsapp_automation_delivery(
                &state,
                request.delivery_agent_id.as_deref(),
            )?;
            let destination = tauri::async_runtime::spawn_blocking(move || {
                crate::whatsapp::deliver_whatsapp_automation_output(target, &name, &result)
            })
            .await
            .map_err(|_| "WhatsApp delivery stopped unexpectedly.".to_string())??;
            Ok(AutomationDeliveryResult {
                channel: "whatsapp".to_string(),
                destination: destination.clone(),
                detail: format!("Result sent to WhatsApp {destination}."),
            })
        }
        "email" => {
            let db = state.db.clone();
            let destination = tauri::async_runtime::spawn_blocking(move || {
                crate::commands::deliver_automation_email(&db, &name, &result)
            })
            .await
            .map_err(|_| "Email delivery stopped unexpectedly.".to_string())??;
            Ok(AutomationDeliveryResult {
                channel: "email".to_string(),
                destination: destination.clone(),
                detail: format!("Result emailed to {destination}."),
            })
        }
        "notion" => {
            let db = state.db.clone();
            let destination = tauri::async_runtime::spawn_blocking(move || {
                crate::commands::deliver_automation_notion(&db, &name, &result)
            })
            .await
            .map_err(|_| "Notion delivery stopped unexpectedly.".to_string())??;
            Ok(AutomationDeliveryResult {
                channel: "notion".to_string(),
                destination: destination.clone(),
                detail: "Result saved as a new Notion page.".to_string(),
            })
        }
        "file" => {
            let destination = deliver_to_file(&app, &name, &result)?;
            Ok(AutomationDeliveryResult {
                channel: "file".to_string(),
                destination: destination.clone(),
                detail: format!("Result saved to {destination}."),
            })
        }
        _ => Err(
            "This automation has an unknown result destination. Edit it and choose one again."
                .to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        bounded_result, inferred_task_category, output_requires_online, safe_file_stem,
        MAX_DELIVERY_CHARS,
    };

    #[test]
    fn file_names_never_escape_the_results_directory() {
        let stem = safe_file_stem("../../My daily: report?");
        assert_eq!(stem, "My-daily-report");
        assert!(!stem.contains('/'));
        assert!(!stem.contains('\\'));
        assert!(!stem.contains(".."));
    }

    #[test]
    fn oversized_delivery_is_bounded_on_character_boundaries() {
        let input = "é".repeat(MAX_DELIVERY_CHARS + 20);
        let bounded = bounded_result(&input).unwrap();
        assert!(bounded.starts_with('é'));
        assert!(bounded.contains("[Result truncated by GreenCube"));
    }

    #[test]
    fn custom_connected_and_live_tasks_are_preflighted_as_online() {
        assert_eq!(
            inferred_task_category("custom", "Check my Gmail inbox"),
            "gmail"
        );
        assert_eq!(
            inferred_task_category("custom", "Use live search for current weather"),
            "web"
        );
        assert_eq!(
            inferred_task_category("custom", "Summarize this local text"),
            "custom"
        );
        assert!(output_requires_online("telegram"));
        assert!(output_requires_online("whatsapp"));
        assert!(!output_requires_online("file"));
        assert!(crate::commands::automation_prompt_requires_online(
            "Check the latest stable React version"
        ));
        assert!(!crate::commands::automation_prompt_requires_online(
            "Summarize this local meeting note"
        ));
    }
}
