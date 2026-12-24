//! The outside accounts and services GreenCube can use: where their keys come from, whether each
//! is connected, and the list of them shown in Settings. Signing in is in `oauth`.

use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::db;

pub(crate) const GOOGLE_CLIENT_ID_SETTING: &str = "google.client_id";
pub(crate) const GOOGLE_CLIENT_SECRET_SETTING: &str = "google.client_secret";
pub(crate) const GOOGLE_ACCESS_TOKEN_SETTING: &str = "google.access_token";
pub(crate) const GOOGLE_REFRESH_TOKEN_SETTING: &str = "google.refresh_token";
pub(crate) const GOOGLE_GRANTED_SCOPES_SETTING: &str = "google.granted_scopes";
pub(crate) const GOOGLE_ACCESS_TOKEN_EXPIRES_AT_SETTING: &str = "google.access_token_expires_at";
pub(crate) const GOOGLE_ACCOUNT_EMAIL_SETTING: &str = "google.account_email";
pub(crate) const GOOGLE_PLACES_API_KEY_SETTING: &str = "google.places_api_key";
pub(crate) const GOOGLE_CONNECTED_AT_SETTING: &str = "google.connected_at";
pub(crate) const GOOGLE_LAST_TOKEN_REFRESHED_AT_SETTING: &str = "google.last_token_refreshed_at";
pub(crate) const MICROSOFT_365_TENANT_ID_SETTING: &str = "microsoft365.tenant_id";
pub(crate) const MICROSOFT_365_CLIENT_ID_SETTING: &str = "microsoft365.client_id";
pub(crate) const MICROSOFT_365_CLIENT_SECRET_SETTING: &str = "microsoft365.client_secret";
pub(crate) const MICROSOFT_365_ACCESS_TOKEN_SETTING: &str = "microsoft365.access_token";
pub(crate) const MICROSOFT_365_REFRESH_TOKEN_SETTING: &str = "microsoft365.refresh_token";
pub(crate) const MICROSOFT_365_ACCESS_TOKEN_EXPIRES_AT_SETTING: &str = "microsoft365.access_token_expires_at";
pub(crate) const MICROSOFT_365_ACCOUNT_EMAIL_SETTING: &str = "microsoft365.account_email";
pub(crate) const MICROSOFT_365_CONNECTED_AT_SETTING: &str = "microsoft365.connected_at";
pub(crate) const MICROSOFT_365_LAST_TOKEN_REFRESHED_AT_SETTING: &str = "microsoft365.last_token_refreshed_at";
pub(crate) const GITHUB_CLIENT_ID_SETTING: &str = "github.client_id";
pub(crate) const GITHUB_CLIENT_SECRET_SETTING: &str = "github.client_secret";
pub(crate) const GITHUB_ACCESS_TOKEN_SETTING: &str = "github.access_token";
pub(crate) const GITHUB_ACCOUNT_LOGIN_SETTING: &str = "github.account_login";
pub(crate) const GITHUB_CONNECTED_AT_SETTING: &str = "github.connected_at";
pub(crate) const NOTION_CLIENT_ID_SETTING: &str = "notion.client_id";
pub(crate) const NOTION_CLIENT_SECRET_SETTING: &str = "notion.client_secret";
pub(crate) const NOTION_ACCESS_TOKEN_SETTING: &str = "notion.access_token";
pub(crate) const NOTION_REFRESH_TOKEN_SETTING: &str = "notion.refresh_token";
pub(crate) const NOTION_WORKSPACE_NAME_SETTING: &str = "notion.workspace_name";
pub(crate) const NOTION_WORKSPACE_ID_SETTING: &str = "notion.workspace_id";
pub(crate) const NOTION_ACCOUNT_NAME_SETTING: &str = "notion.account_name";
pub(crate) const NOTION_CONNECTED_AT_SETTING: &str = "notion.connected_at";
pub(crate) const NOTION_LAST_TOKEN_REFRESHED_AT_SETTING: &str = "notion.last_token_refreshed_at";
pub(crate) const DROPBOX_CLIENT_ID_SETTING: &str = "dropbox.client_id";
pub(crate) const DROPBOX_CLIENT_SECRET_SETTING: &str = "dropbox.client_secret";
pub(crate) const DROPBOX_ACCESS_TOKEN_SETTING: &str = "dropbox.access_token";
pub(crate) const DROPBOX_REFRESH_TOKEN_SETTING: &str = "dropbox.refresh_token";
pub(crate) const DROPBOX_ACCOUNT_EMAIL_SETTING: &str = "dropbox.account_email";
pub(crate) const DROPBOX_ACCOUNT_NAME_SETTING: &str = "dropbox.account_name";
pub(crate) const DROPBOX_CONNECTED_AT_SETTING: &str = "dropbox.connected_at";
pub(crate) const DROPBOX_LAST_TOKEN_REFRESHED_AT_SETTING: &str = "dropbox.last_token_refreshed_at";
pub(crate) const SLACK_CLIENT_ID_SETTING: &str = "slack.client_id";
pub(crate) const SLACK_CLIENT_SECRET_SETTING: &str = "slack.client_secret";
pub(crate) const SLACK_SIGNING_SECRET_SETTING: &str = "slack.signing_secret";
pub(crate) const SLACK_BOT_TOKEN_SETTING: &str = "slack.bot_token";
pub(crate) const SLACK_WORKSPACE_NAME_SETTING: &str = "slack.workspace_name";
pub(crate) const SLACK_TEAM_ID_SETTING: &str = "slack.team_id";
pub(crate) const SLACK_CONNECTED_AT_SETTING: &str = "slack.connected_at";
pub(crate) const APPLE_ID_SETTING: &str = "apple.apple_id";
pub(crate) const APPLE_APP_SPECIFIC_PASSWORD_SETTING: &str = "apple.app_specific_password";
pub(crate) const APPLE_ACCOUNT_EMAIL_SETTING: &str = "apple.account_email";
pub(crate) const APPLE_CONNECTED_AT_SETTING: &str = "apple.connected_at";
pub(crate) const APPLE_PROTOCOL_VALIDATION_SETTING: &str = "apple.protocol_validation";
pub(crate) const APPLE_PROTOCOL_VALIDATION_VERSION: &str = "caldav+carddav+imap:v1";

#[derive(Serialize)]
pub struct GoogleWorkspaceStatus {
    pub client_id_configured: bool,
    pub client_secret_configured: bool,
    pub access_token_configured: bool,
    pub refresh_token_configured: bool,
    pub access_token_expires_at: Option<i64>,
    pub account_email: Option<String>,
    pub signed_in: bool,
    pub remembered_on_device: bool,
    pub connected_at: Option<i64>,
    pub last_token_refresh_at: Option<i64>,
    pub gmail_ready: bool,
    pub calendar_ready: bool,
    pub places_api_key_configured: bool,
    pub places_ready: bool,
}

#[derive(Serialize)]
pub struct Microsoft365Status {
    pub tenant_id_configured: bool,
    pub client_id_configured: bool,
    pub access_token_configured: bool,
    pub refresh_token_configured: bool,
    pub access_token_expires_at: Option<i64>,
    pub account_email: Option<String>,
    pub signed_in: bool,
    pub remembered_on_device: bool,
    pub connected_at: Option<i64>,
    pub last_token_refresh_at: Option<i64>,
    pub mail_ready: bool,
    pub calendar_ready: bool,
}

#[derive(Serialize)]
pub struct GitHubStatus {
    pub client_id_configured: bool,
    pub client_secret_configured: bool,
    pub access_token_configured: bool,
    pub account_login: Option<String>,
    pub signed_in: bool,
    pub remembered_on_device: bool,
    pub connected_at: Option<i64>,
    pub repo_ready: bool,
    pub issue_ready: bool,
}

#[derive(Serialize)]
pub struct NotionStatus {
    pub client_id_configured: bool,
    pub client_secret_configured: bool,
    pub access_token_configured: bool,
    pub refresh_token_configured: bool,
    pub workspace_name: Option<String>,
    pub workspace_id: Option<String>,
    pub account_name: Option<String>,
    pub signed_in: bool,
    pub remembered_on_device: bool,
    pub connected_at: Option<i64>,
    pub last_token_refresh_at: Option<i64>,
    pub search_ready: bool,
    pub page_create_ready: bool,
}

#[derive(Serialize)]
pub struct DropboxStatus {
    pub client_id_configured: bool,
    pub client_secret_configured: bool,
    pub access_token_configured: bool,
    pub refresh_token_configured: bool,
    pub account_email: Option<String>,
    pub account_name: Option<String>,
    pub signed_in: bool,
    pub remembered_on_device: bool,
    pub connected_at: Option<i64>,
    pub last_token_refresh_at: Option<i64>,
    pub file_list_ready: bool,
    pub upload_ready: bool,
}

#[derive(Serialize)]
pub struct SlackStatus {
    pub client_id_configured: bool,
    pub client_secret_configured: bool,
    pub signing_secret_configured: bool,
    pub bot_token_configured: bool,
    pub workspace_name: Option<String>,
    pub team_id: Option<String>,
    pub signed_in: bool,
    pub remembered_on_device: bool,
    pub connected_at: Option<i64>,
    pub message_ready: bool,
    pub channel_lookup_ready: bool,
}

#[derive(Serialize)]
pub struct AppleICloudStatus {
    pub apple_id_configured: bool,
    pub app_specific_password_configured: bool,
    pub native_macos_available: bool,
    pub requires_app_specific_password: bool,
    pub account_email: Option<String>,
    pub signed_in: bool,
    pub remembered_on_device: bool,
    pub connected_at: Option<i64>,
    pub mail_ready: bool,
    pub mail_send_ready: bool,
    pub calendar_ready: bool,
    pub contacts_ready: bool,
    pub reminders_ready: bool,
    pub drive_ready: bool,
}

#[derive(Serialize, Clone)]
pub struct AppIntegrationSetupField {
    pub key: String,
    pub label: String,
    pub required: bool,
    pub secret: bool,
    pub placeholder: String,
}

#[derive(Serialize, Clone)]
pub struct AppIntegrationStatus {
    pub id: String,
    pub title: String,
    pub category: String,
    pub status: String,
    pub auth_kind: String,
    pub summary: String,
    pub detail: String,
    pub connected_account: Option<String>,
    pub remembered_on_device: bool,
    pub requires_owner_setup: bool,
    pub owner_setup_complete: bool,
    pub user_sign_in_required: bool,
    pub owner_setup_fields: Vec<AppIntegrationSetupField>,
    pub supported_actions: Vec<String>,
}

#[derive(Clone, Default)]
pub(crate) struct GoogleWorkspaceCredentials {
    pub(crate) client_id: Option<String>,
    pub(crate) client_secret: Option<String>,
    pub(crate) access_token: Option<String>,
    pub(crate) refresh_token: Option<String>,
    pub(crate) access_token_expires_at: Option<i64>,
    pub(crate) account_email: Option<String>,
    pub(crate) places_api_key: Option<String>,
    pub(crate) connected_at: Option<i64>,
    pub(crate) last_token_refresh_at: Option<i64>,
}

#[derive(Clone, Default)]
pub(crate) struct Microsoft365Credentials {
    pub(crate) tenant_id: Option<String>,
    pub(crate) client_id: Option<String>,
    pub(crate) client_secret: Option<String>,
    pub(crate) access_token: Option<String>,
    pub(crate) refresh_token: Option<String>,
    pub(crate) access_token_expires_at: Option<i64>,
    pub(crate) account_email: Option<String>,
    pub(crate) connected_at: Option<i64>,
    pub(crate) last_token_refresh_at: Option<i64>,
}

#[derive(Clone, Default)]
pub(crate) struct GitHubCredentials {
    pub(crate) client_id: Option<String>,
    pub(crate) client_secret: Option<String>,
    pub(crate) access_token: Option<String>,
    pub(crate) account_login: Option<String>,
    pub(crate) connected_at: Option<i64>,
}

#[derive(Clone, Default)]
pub(crate) struct NotionCredentials {
    pub(crate) client_id: Option<String>,
    pub(crate) client_secret: Option<String>,
    pub(crate) access_token: Option<String>,
    pub(crate) refresh_token: Option<String>,
    pub(crate) workspace_name: Option<String>,
    pub(crate) workspace_id: Option<String>,
    pub(crate) account_name: Option<String>,
    pub(crate) connected_at: Option<i64>,
    pub(crate) last_token_refresh_at: Option<i64>,
}

#[derive(Clone, Default)]
pub(crate) struct DropboxCredentials {
    pub(crate) client_id: Option<String>,
    pub(crate) client_secret: Option<String>,
    pub(crate) access_token: Option<String>,
    pub(crate) refresh_token: Option<String>,
    pub(crate) account_email: Option<String>,
    pub(crate) account_name: Option<String>,
    pub(crate) connected_at: Option<i64>,
    pub(crate) last_token_refresh_at: Option<i64>,
}

#[derive(Clone, Default)]
pub(crate) struct SlackCredentials {
    pub(crate) client_id: Option<String>,
    pub(crate) client_secret: Option<String>,
    pub(crate) signing_secret: Option<String>,
    pub(crate) bot_token: Option<String>,
    pub(crate) workspace_name: Option<String>,
    pub(crate) team_id: Option<String>,
    pub(crate) connected_at: Option<i64>,
}

#[derive(Clone, Default)]
pub(crate) struct AppleICloudCredentials {
    pub(crate) apple_id: Option<String>,
    pub(crate) app_specific_password: Option<String>,
    pub(crate) account_email: Option<String>,
    pub(crate) connected_at: Option<i64>,
    pub(crate) protocols_validated: bool,
}

// --- Keys -------------------------------------------------------------------------------------

pub(crate) fn configured_nonempty_env(keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// A key set in the environment: `GREENCUBE_NEWS_API_KEY`, then `NEWS_API_KEY`.
pub(crate) fn from_env(name: &str) -> Option<String> {
    configured_nonempty_env(&[&format!("GREENCUBE_{name}"), name])
}

fn configured_nonempty_embedded(value: Option<&'static str>) -> Option<String> {
    value
        .map(|raw| raw.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(debug_assertions)]
pub(crate) fn configured_local_integration_value(key: &str) -> Option<String> {
    let manifest_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("google_workspace.config.json");
    let contents = std::fs::read_to_string(manifest_path).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(&contents).ok()?;
    parsed
        .get(key)
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(not(debug_assertions))]
pub(crate) fn configured_local_integration_value(_key: &str) -> Option<String> {
    // Release builds must never reach back into the build machine's ignored
    // owner configuration. Production credentials belong in user settings or
    // a server-side OAuth/token broker, not beside the source tree.
    None
}

/// Built into the installer (build.rs). Only what is public by nature: an app's ID, no secrets.
fn embedded(name: &str) -> Option<String> {
    configured_nonempty_embedded(match name {
        "MICROSOFT_365_TENANT_ID" => option_env!("GREENCUBE_EMBEDDED_MICROSOFT_365_TENANT_ID"),
        "MICROSOFT_365_CLIENT_ID" => option_env!("GREENCUBE_EMBEDDED_MICROSOFT_365_CLIENT_ID"),
        "GITHUB_CLIENT_ID" => option_env!("GREENCUBE_EMBEDDED_GITHUB_CLIENT_ID"),
        "NOTION_CLIENT_ID" => option_env!("GREENCUBE_EMBEDDED_NOTION_CLIENT_ID"),
        "DROPBOX_CLIENT_ID" => option_env!("GREENCUBE_EMBEDDED_DROPBOX_CLIENT_ID"),
        "SLACK_CLIENT_ID" => option_env!("GREENCUBE_EMBEDDED_SLACK_CLIENT_ID"),
        "SPOTIFY_CLIENT_ID" => option_env!("GREENCUBE_EMBEDDED_SPOTIFY_CLIENT_ID"),
        _ => None,
    })
}

/// A key that comes with the app, `GITHUB_CLIENT_ID` for one: the environment, the installer,
/// then the owner's file on a development machine.
pub(crate) fn packaged(name: &str) -> Option<String> {
    from_env(name)
        .or_else(|| embedded(name))
        .or_else(|| configured_local_integration_value(&name.to_ascii_lowercase()))
}

pub(crate) fn configured_google_client_id() -> Option<String> {
    from_env("GOOGLE_CLIENT_ID")
        .or_else(|| configured_nonempty_embedded(option_env!("GREENCUBE_EMBEDDED_GOOGLE_CLIENT_ID")))
        .or_else(|| configured_local_integration_value("client_id"))
        .or_else(|| configured_nonempty_embedded(option_env!("GREENCUBE_EMBEDDED_GMAIL_CLIENT_ID")))
}

pub(crate) fn configured_google_client_secret() -> Option<String> {
    from_env("GOOGLE_CLIENT_SECRET")
        // The "Desktop app" client built into the installer, with the client ID above (build.rs).
        .or_else(|| configured_nonempty_embedded(option_env!("GREENCUBE_EMBEDDED_GMAIL_CLIENT_SECRET")))
        .or_else(|| configured_local_integration_value("client_secret"))
}

/// Google's sign-in can be offered: a client is built in or set.
pub(crate) fn google_sign_in_available() -> bool {
    configured_google_client_id().is_some()
}

pub(crate) fn configured_google_places_api_key() -> Option<String> {
    configured_nonempty_env(&[
        "GREENCUBE_GOOGLE_PLACES_API_KEY",
        "GOOGLE_PLACES_API_KEY",
        "GREENCUBE_GOOGLE_MAPS_API_KEY",
        "GOOGLE_MAPS_API_KEY",
    ])
    .or_else(|| configured_nonempty_embedded(option_env!("GREENCUBE_EMBEDDED_GOOGLE_PLACES_API_KEY")))
    .or_else(|| configured_local_integration_value("places_api_key"))
}

// --- What is saved for each account -----------------------------------------------------------

pub(crate) fn load_nonempty_setting(db: &db::Db, key: &str) -> Option<String> {
    db.get_app_setting_value(key)
        .ok()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub(crate) fn load_i64_setting(db: &db::Db, key: &str) -> Option<i64> {
    load_nonempty_setting(db, key).and_then(|value| value.parse::<i64>().ok())
}

/// A Google token as saved: sealed with Windows' per-user protection (`secret_store`). One
/// saved before that was plain text and still reads.
pub(crate) fn load_google_token(db: &db::Db, key: &str) -> Option<String> {
    let saved = load_nonempty_setting(db, key)?;
    Some(crate::secret_store::reveal(&saved).unwrap_or(saved))
}

pub(crate) fn integration_owner_setting_key(integration_id: &str, field_key: &str) -> String {
    format!("integration.{integration_id}.{field_key}")
}

/// "github.access_token" as saved, else `GITHUB_ACCESS_TOKEN` in the environment.
fn saved_or_env(db: &db::Db, key: &str) -> Option<String> {
    load_nonempty_setting(db, key).or_else(|| from_env(&env_name(key)))
}

fn env_name(key: &str) -> String {
    key.replace('.', "_").to_ascii_uppercase()
}

/// An app key ("github.client_id") as saved with the sign-in, else as saved in the owner's setup,
/// else as it comes with the app.
fn app_key(db: &db::Db, key: &str) -> Option<String> {
    load_nonempty_setting(db, key)
        .or_else(|| load_nonempty_setting(db, &format!("integration.{key}")))
        .or_else(|| packaged(&env_name(key)))
}

/// Microsoft's app keys answer to a second name in the environment, `MICROSOFT_CLIENT_ID`.
fn microsoft_app_key(db: &db::Db, field: &str) -> Option<String> {
    let upper = field.to_ascii_uppercase();
    let name = format!("MICROSOFT_365_{upper}");
    load_nonempty_setting(db, &format!("microsoft365.{field}"))
        .or_else(|| load_nonempty_setting(db, &integration_owner_setting_key("microsoft-365", field)))
        .or_else(|| {
            configured_nonempty_env(&[
                &format!("GREENCUBE_{name}"),
                &name,
                &format!("GREENCUBE_MICROSOFT_{upper}"),
                &format!("MICROSOFT_{upper}"),
            ])
        })
        .or_else(|| embedded(&name))
        .or_else(|| configured_local_integration_value(&name.to_ascii_lowercase()))
}

/// Reads something from the saved settings, holding them only while it reads.
pub(crate) fn from_saved<T>(db: &Arc<Mutex<db::Db>>, read: impl FnOnce(&db::Db) -> T) -> Result<T, String> {
    Ok(read(&*db.lock().map_err(|e| format!("DB lock error: {e}"))?))
}

pub(crate) fn load_google_workspace_credentials_from_db(db: &db::Db) -> GoogleWorkspaceCredentials {
    GoogleWorkspaceCredentials {
        client_id: load_nonempty_setting(db, GOOGLE_CLIENT_ID_SETTING).or_else(configured_google_client_id),
        client_secret: load_nonempty_setting(db, GOOGLE_CLIENT_SECRET_SETTING).or_else(configured_google_client_secret),
        access_token: load_google_token(db, GOOGLE_ACCESS_TOKEN_SETTING).or_else(|| from_env("GOOGLE_ACCESS_TOKEN")),
        refresh_token: load_google_token(db, GOOGLE_REFRESH_TOKEN_SETTING).or_else(|| from_env("GOOGLE_REFRESH_TOKEN")),
        access_token_expires_at: load_i64_setting(db, GOOGLE_ACCESS_TOKEN_EXPIRES_AT_SETTING)
            .or_else(|| from_env("GOOGLE_ACCESS_TOKEN_EXPIRES_AT")?.parse().ok()),
        account_email: saved_or_env(db, GOOGLE_ACCOUNT_EMAIL_SETTING),
        places_api_key: load_nonempty_setting(db, GOOGLE_PLACES_API_KEY_SETTING).or_else(configured_google_places_api_key),
        connected_at: load_i64_setting(db, GOOGLE_CONNECTED_AT_SETTING),
        last_token_refresh_at: load_i64_setting(db, GOOGLE_LAST_TOKEN_REFRESHED_AT_SETTING),
    }
}

pub(crate) fn load_microsoft_365_credentials_from_db(db: &db::Db) -> Microsoft365Credentials {
    let own = |key, name| load_nonempty_setting(db, key).or_else(|| from_env(name));
    Microsoft365Credentials {
        tenant_id: microsoft_app_key(db, "tenant_id").or_else(|| Some("common".to_string())),
        client_id: microsoft_app_key(db, "client_id"),
        client_secret: microsoft_app_key(db, "client_secret"),
        access_token: own(MICROSOFT_365_ACCESS_TOKEN_SETTING, "MICROSOFT_365_ACCESS_TOKEN"),
        refresh_token: own(MICROSOFT_365_REFRESH_TOKEN_SETTING, "MICROSOFT_365_REFRESH_TOKEN"),
        access_token_expires_at: load_i64_setting(db, MICROSOFT_365_ACCESS_TOKEN_EXPIRES_AT_SETTING)
            .or_else(|| from_env("MICROSOFT_365_ACCESS_TOKEN_EXPIRES_AT")?.parse().ok()),
        account_email: own(MICROSOFT_365_ACCOUNT_EMAIL_SETTING, "MICROSOFT_365_ACCOUNT_EMAIL"),
        connected_at: load_i64_setting(db, MICROSOFT_365_CONNECTED_AT_SETTING),
        last_token_refresh_at: load_i64_setting(db, MICROSOFT_365_LAST_TOKEN_REFRESHED_AT_SETTING),
    }
}

pub(crate) fn load_github_credentials_from_db(db: &db::Db) -> GitHubCredentials {
    GitHubCredentials {
        client_id: app_key(db, GITHUB_CLIENT_ID_SETTING),
        client_secret: app_key(db, GITHUB_CLIENT_SECRET_SETTING),
        access_token: saved_or_env(db, GITHUB_ACCESS_TOKEN_SETTING),
        account_login: saved_or_env(db, GITHUB_ACCOUNT_LOGIN_SETTING),
        connected_at: load_i64_setting(db, GITHUB_CONNECTED_AT_SETTING),
    }
}

pub(crate) fn load_notion_credentials_from_db(db: &db::Db) -> NotionCredentials {
    NotionCredentials {
        client_id: app_key(db, NOTION_CLIENT_ID_SETTING),
        client_secret: app_key(db, NOTION_CLIENT_SECRET_SETTING),
        access_token: saved_or_env(db, NOTION_ACCESS_TOKEN_SETTING),
        refresh_token: saved_or_env(db, NOTION_REFRESH_TOKEN_SETTING),
        workspace_name: saved_or_env(db, NOTION_WORKSPACE_NAME_SETTING),
        workspace_id: saved_or_env(db, NOTION_WORKSPACE_ID_SETTING),
        account_name: saved_or_env(db, NOTION_ACCOUNT_NAME_SETTING),
        connected_at: load_i64_setting(db, NOTION_CONNECTED_AT_SETTING),
        last_token_refresh_at: load_i64_setting(db, NOTION_LAST_TOKEN_REFRESHED_AT_SETTING),
    }
}

pub(crate) fn load_dropbox_credentials_from_db(db: &db::Db) -> DropboxCredentials {
    DropboxCredentials {
        client_id: app_key(db, DROPBOX_CLIENT_ID_SETTING),
        client_secret: app_key(db, DROPBOX_CLIENT_SECRET_SETTING),
        access_token: saved_or_env(db, DROPBOX_ACCESS_TOKEN_SETTING),
        refresh_token: saved_or_env(db, DROPBOX_REFRESH_TOKEN_SETTING),
        account_email: saved_or_env(db, DROPBOX_ACCOUNT_EMAIL_SETTING),
        account_name: saved_or_env(db, DROPBOX_ACCOUNT_NAME_SETTING),
        connected_at: load_i64_setting(db, DROPBOX_CONNECTED_AT_SETTING),
        last_token_refresh_at: load_i64_setting(db, DROPBOX_LAST_TOKEN_REFRESHED_AT_SETTING),
    }
}

pub(crate) fn load_slack_credentials_from_db(db: &db::Db) -> SlackCredentials {
    SlackCredentials {
        client_id: app_key(db, SLACK_CLIENT_ID_SETTING),
        client_secret: app_key(db, SLACK_CLIENT_SECRET_SETTING),
        signing_secret: app_key(db, SLACK_SIGNING_SECRET_SETTING),
        bot_token: app_key(db, SLACK_BOT_TOKEN_SETTING),
        workspace_name: load_nonempty_setting(db, SLACK_WORKSPACE_NAME_SETTING),
        team_id: load_nonempty_setting(db, SLACK_TEAM_ID_SETTING),
        connected_at: load_i64_setting(db, SLACK_CONNECTED_AT_SETTING),
    }
}

pub(crate) fn load_apple_icloud_credentials_from_db(db: &db::Db) -> AppleICloudCredentials {
    AppleICloudCredentials {
        apple_id: load_nonempty_setting(db, APPLE_ID_SETTING),
        app_specific_password: load_nonempty_setting(db, APPLE_APP_SPECIFIC_PASSWORD_SETTING),
        account_email: load_nonempty_setting(db, APPLE_ACCOUNT_EMAIL_SETTING),
        connected_at: load_i64_setting(db, APPLE_CONNECTED_AT_SETTING),
        protocols_validated: load_nonempty_setting(db, APPLE_PROTOCOL_VALIDATION_SETTING)
            .as_deref()
            == Some(APPLE_PROTOCOL_VALIDATION_VERSION),
    }
}

// --- Whether each is connected ----------------------------------------------------------------

/// (signed in, signed in for good): an app ID and a token, and the second needs one that renews.
fn signed_in(client_id: &Option<String>, access: &Option<String>, refresh: &Option<String>) -> (bool, bool) {
    let signed_in = client_id.is_some() && (access.is_some() || refresh.is_some());
    (signed_in, signed_in && refresh.is_some())
}

pub(crate) fn build_google_workspace_status_from_credentials(credentials: &GoogleWorkspaceCredentials) -> GoogleWorkspaceStatus {
    let (signed_in, remembered_on_device) = signed_in(&credentials.client_id, &credentials.access_token, &credentials.refresh_token);
    GoogleWorkspaceStatus {
        client_id_configured: credentials.client_id.is_some(),
        client_secret_configured: credentials.client_secret.is_some(),
        access_token_configured: credentials.access_token.is_some(),
        refresh_token_configured: credentials.refresh_token.is_some(),
        access_token_expires_at: credentials.access_token_expires_at,
        account_email: credentials.account_email.clone(),
        signed_in,
        remembered_on_device,
        connected_at: credentials.connected_at,
        last_token_refresh_at: credentials.last_token_refresh_at,
        gmail_ready: signed_in,
        calendar_ready: signed_in,
        places_api_key_configured: credentials.places_api_key.is_some(),
        places_ready: credentials.places_api_key.is_some(),
    }
}

pub(crate) fn build_google_workspace_status_from_db(db: &db::Db) -> GoogleWorkspaceStatus {
    build_google_workspace_status_from_credentials(&load_google_workspace_credentials_from_db(db))
}

pub(crate) fn build_microsoft_365_status_from_credentials(credentials: &Microsoft365Credentials) -> Microsoft365Status {
    let (signed_in, remembered_on_device) = signed_in(&credentials.client_id, &credentials.access_token, &credentials.refresh_token);
    Microsoft365Status {
        tenant_id_configured: credentials.tenant_id.is_some(),
        client_id_configured: credentials.client_id.is_some(),
        access_token_configured: credentials.access_token.is_some(),
        refresh_token_configured: credentials.refresh_token.is_some(),
        access_token_expires_at: credentials.access_token_expires_at,
        account_email: credentials.account_email.clone(),
        signed_in,
        remembered_on_device,
        connected_at: credentials.connected_at,
        last_token_refresh_at: credentials.last_token_refresh_at,
        mail_ready: signed_in,
        calendar_ready: signed_in,
    }
}

pub(crate) fn build_microsoft_365_status_from_db(db: &db::Db) -> Microsoft365Status {
    build_microsoft_365_status_from_credentials(&load_microsoft_365_credentials_from_db(db))
}

pub(crate) fn build_github_status_from_credentials(credentials: &GitHubCredentials) -> GitHubStatus {
    let signed_in = credentials.client_id.is_some() && credentials.access_token.is_some();
    GitHubStatus {
        client_id_configured: credentials.client_id.is_some(),
        client_secret_configured: credentials.client_secret.is_some(),
        access_token_configured: credentials.access_token.is_some(),
        account_login: credentials.account_login.clone(),
        signed_in,
        remembered_on_device: signed_in,
        connected_at: credentials.connected_at,
        repo_ready: signed_in,
        issue_ready: signed_in,
    }
}

pub(crate) fn build_github_status_from_db(db: &db::Db) -> GitHubStatus {
    build_github_status_from_credentials(&load_github_credentials_from_db(db))
}

pub(crate) fn build_notion_status_from_credentials(credentials: &NotionCredentials) -> NotionStatus {
    let (signed_in, remembered_on_device) = signed_in(&credentials.client_id, &credentials.access_token, &credentials.refresh_token);
    NotionStatus {
        client_id_configured: credentials.client_id.is_some(),
        client_secret_configured: credentials.client_secret.is_some(),
        access_token_configured: credentials.access_token.is_some(),
        refresh_token_configured: credentials.refresh_token.is_some(),
        workspace_name: credentials.workspace_name.clone(),
        workspace_id: credentials.workspace_id.clone(),
        account_name: credentials.account_name.clone(),
        signed_in,
        remembered_on_device,
        connected_at: credentials.connected_at,
        last_token_refresh_at: credentials.last_token_refresh_at,
        search_ready: signed_in,
        page_create_ready: signed_in,
    }
}

pub(crate) fn build_notion_status_from_db(db: &db::Db) -> NotionStatus {
    build_notion_status_from_credentials(&load_notion_credentials_from_db(db))
}

pub(crate) fn build_dropbox_status_from_credentials(credentials: &DropboxCredentials) -> DropboxStatus {
    let (signed_in, remembered_on_device) = signed_in(&credentials.client_id, &credentials.access_token, &credentials.refresh_token);
    DropboxStatus {
        client_id_configured: credentials.client_id.is_some(),
        client_secret_configured: credentials.client_secret.is_some(),
        access_token_configured: credentials.access_token.is_some(),
        refresh_token_configured: credentials.refresh_token.is_some(),
        account_email: credentials.account_email.clone(),
        account_name: credentials.account_name.clone(),
        signed_in,
        remembered_on_device,
        connected_at: credentials.connected_at,
        last_token_refresh_at: credentials.last_token_refresh_at,
        file_list_ready: signed_in,
        upload_ready: signed_in,
    }
}

pub(crate) fn build_dropbox_status_from_db(db: &db::Db) -> DropboxStatus {
    build_dropbox_status_from_credentials(&load_dropbox_credentials_from_db(db))
}

pub(crate) fn build_slack_status_from_credentials(credentials: &SlackCredentials) -> SlackStatus {
    let signed_in = credentials.bot_token.is_some();
    SlackStatus {
        client_id_configured: credentials.client_id.is_some(),
        client_secret_configured: credentials.client_secret.is_some(),
        signing_secret_configured: credentials.signing_secret.is_some(),
        bot_token_configured: signed_in,
        workspace_name: credentials.workspace_name.clone(),
        team_id: credentials.team_id.clone(),
        signed_in,
        remembered_on_device: signed_in,
        connected_at: credentials.connected_at,
        message_ready: signed_in,
        channel_lookup_ready: signed_in,
    }
}

pub(crate) fn build_slack_status_from_db(db: &db::Db) -> SlackStatus {
    build_slack_status_from_credentials(&load_slack_credentials_from_db(db))
}

pub(crate) fn build_apple_icloud_status_from_credentials_with_native(
    credentials: &AppleICloudCredentials,
    native_macos_available: bool,
) -> AppleICloudStatus {
    let apple_id_configured = credentials.apple_id.is_some();
    let app_specific_password_configured = credentials.app_specific_password.is_some();
    let protocol_ready =
        apple_id_configured && app_specific_password_configured && credentials.protocols_validated;
    let signed_in = protocol_ready;
    let remembered_on_device = signed_in;

    AppleICloudStatus {
        apple_id_configured,
        app_specific_password_configured,
        native_macos_available,
        requires_app_specific_password: true,
        account_email: credentials
            .account_email
            .clone()
            .or_else(|| credentials.apple_id.clone()),
        signed_in,
        remembered_on_device,
        connected_at: credentials.connected_at,
        mail_ready: protocol_ready,
        // iCloud protocol credentials currently power read-only IMAP. The
        // native macOS sender exists, but cfg!(macOS) alone cannot prove that
        // Mail has an account or that Automation permission was granted.
        mail_send_ready: false,
        calendar_ready: protocol_ready,
        contacts_ready: protocol_ready,
        reminders_ready: protocol_ready,
        // There is no iCloud Drive protocol/native adapter in this build.
        drive_ready: false,
    }
}

pub(crate) fn build_apple_icloud_status_from_db(db: &db::Db) -> AppleICloudStatus {
    build_apple_icloud_status_from_credentials_with_native(&load_apple_icloud_credentials_from_db(db), cfg!(target_os = "macos"))
}

// --- Services planned, with the keys their owner would set up ----------------------------------

pub(crate) struct PlannedAppIntegrationBlueprint {
    pub(crate) id: &'static str,
    title: &'static str,
    category: &'static str,
    pub(crate) auth_kind: &'static str,
    summary: &'static str,
    detail: &'static str,
    pub(crate) requires_owner_setup: bool,
    pub(crate) user_sign_in_required: bool,
    pub(crate) owner_setup_fields: Vec<AppIntegrationSetupField>,
    supported_actions: Vec<&'static str>,
}

fn setup_field(key: &str, label: &str, secret: bool, placeholder: &str) -> AppIntegrationSetupField {
    AppIntegrationSetupField { key: key.to_string(), label: label.to_string(), required: true, secret, placeholder: placeholder.to_string() }
}

fn optional_field(key: &str, label: &str, secret: bool, placeholder: &str) -> AppIntegrationSetupField {
    AppIntegrationSetupField { required: false, ..setup_field(key, label, secret, placeholder) }
}

fn common_oauth_owner_setup_fields() -> Vec<AppIntegrationSetupField> {
    vec![
        setup_field("client_id", "Client ID", false, "Provider OAuth app client ID"),
        setup_field("client_secret", "Client secret", true, "Provider OAuth app client secret"),
        optional_field("redirect_uri", "Redirect URI", false, "http://127.0.0.1:<port>/oauth/callback"),
    ]
}

/// The common sign-in fields after one of the service's own.
fn oauth_fields_after(first: AppIntegrationSetupField) -> Vec<AppIntegrationSetupField> {
    std::iter::once(first).chain(common_oauth_owner_setup_fields()).collect()
}

fn scaffolded_blueprint(
    id: &'static str,
    title: &'static str,
    category: &'static str,
    auth_kind: &'static str,
    summary: &'static str,
    detail: &'static str,
    supported_actions: Vec<&'static str>,
) -> PlannedAppIntegrationBlueprint {
    PlannedAppIntegrationBlueprint {
        id,
        title,
        category,
        auth_kind,
        summary,
        detail,
        requires_owner_setup: true,
        user_sign_in_required: auth_kind == "oauth",
        owner_setup_fields: match auth_kind {
            "api-key" => vec![setup_field("api_key", "API key", true, "provider API key")],
            "webhook" => vec![
                setup_field("webhook_url", "Webhook URL", false, "https://..."),
                optional_field("signing_secret", "Signing secret", true, "webhook signing secret"),
            ],
            _ => common_oauth_owner_setup_fields(),
        },
        supported_actions,
    }
}

/// The first ones, with setup fields of their own where they need them.
fn main_integration_blueprints() -> Vec<PlannedAppIntegrationBlueprint> {
    let jira_site = || setup_field("site_url", "Site URL", false, "https://your-team.atlassian.net");
    vec![
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: vec![
                optional_field("tenant_id", "Tenant ID", false, "common (or a specific tenant ID)"),
                setup_field("client_id", "Client ID", false, "Microsoft app client ID"),
            ],
            ..scaffolded_blueprint("microsoft-365", "Microsoft 365", "workspace", "oauth", "Outlook, Calendar, OneDrive, and Teams from one Microsoft sign-in.", "Microsoft Graph provider for Outlook mail, calendar actions, files, and team workflows.", vec!["send Outlook mail", "read and create calendar events", "search OneDrive files", "work with Teams"])
        },
        PlannedAppIntegrationBlueprint {
            requires_owner_setup: false,
            user_sign_in_required: true,
            owner_setup_fields: Vec::new(),
            ..scaffolded_blueprint("apple-icloud", "Apple / iCloud", "workspace", "icloud-app-password", "iCloud Mail, Calendar, Contacts, and Reminders.", "Users connect their own iCloud account on-device with an Apple ID app-specific password. Apple credentials are never packaged into the app.", vec!["read recent iCloud Mail headers", "read and create calendar events", "read contacts", "read and create reminders"])
        },
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: vec![
                setup_field("bot_token", "Bot token", true, "xoxb-..."),
                optional_field("client_id", "Client ID", false, "Slack app client ID (optional)"),
                optional_field("client_secret", "Client secret", true, "Slack app client secret (optional)"),
                optional_field("signing_secret", "Signing secret", true, "Slack signing secret (optional)"),
            ],
            ..scaffolded_blueprint("slack", "Slack", "collaboration", "workspace-token", "Workspace chat, channels, and threads.", "Slack provider for posting messages and browsing visible workspace channels.", vec!["send channel messages", "list visible channels", "post into installed workspace channels"])
        },
        scaffolded_blueprint("notion", "Notion", "knowledge", "oauth", "Pages, databases, and knowledge retrieval.", "Notion provider scaffold for reading pages, updating docs, and working with databases.", vec!["search docs", "update pages", "work with databases"]),
        PlannedAppIntegrationBlueprint {
            user_sign_in_required: true,
            owner_setup_fields: vec![
                setup_field("client_id", "Client ID", false, "GitHub OAuth app client ID"),
                optional_field("client_secret", "Client secret", true, "GitHub OAuth app client secret (optional)"),
            ],
            ..scaffolded_blueprint("github", "GitHub", "developer", "device-flow", "Issues, pull requests, repos, and code search.", "GitHub provider for remembered sign-in, repository browsing, and issue workflows.", vec!["list repositories", "create issues", "search repositories"])
        },
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: oauth_fields_after(jira_site()),
            ..scaffolded_blueprint("jira", "Jira", "project-management", "oauth", "Tickets, sprints, and engineering workflows.", "Jira provider scaffold for ticket triage, sprint work, and status updates.", vec!["read tickets", "update issues", "manage sprint work"])
        },
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: oauth_fields_after(jira_site()),
            ..scaffolded_blueprint("confluence", "Confluence", "knowledge", "oauth", "Company docs and knowledge base access.", "Confluence provider scaffold for documentation search and page updates.", vec!["search documentation", "read pages", "update docs"])
        },
        scaffolded_blueprint("dropbox", "Dropbox", "files", "oauth", "Cloud file access and sharing.", "Dropbox provider scaffold for reading files, uploads, and shared links.", vec!["browse files", "upload documents", "share links"]),
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: {
                let mut fields = common_oauth_owner_setup_fields();
                fields.push(setup_field("bot_token", "Bot token", true, "Discord bot token"));
                fields
            },
            ..scaffolded_blueprint("discord", "Discord", "communication", "oauth", "Server and DM messaging.", "Discord provider scaffold for community workflows and DMs.", vec!["send messages", "read channels", "support community workflows"])
        },
        scaffolded_blueprint("zoom", "Zoom", "meetings", "oauth", "Meetings and scheduling.", "Zoom provider scaffold for creating meetings and managing schedules.", vec!["schedule meetings", "create call links", "manage upcoming meetings"]),
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: vec![
                setup_field("account_sid", "Account SID", false, "Twilio account SID"),
                setup_field("auth_token", "Auth token", true, "Twilio auth token"),
                setup_field("from_number", "Default from number", false, "+123456789"),
            ],
            ..scaffolded_blueprint("twilio", "Twilio", "communication", "api-key", "SMS and WhatsApp workflows.", "Twilio provider scaffold for messaging, notifications, and contact flows.", vec!["send SMS", "send WhatsApp messages", "run notification workflows"])
        },
        scaffolded_blueprint("hubspot", "HubSpot", "crm", "oauth", "Contacts, deals, and CRM activity.", "HubSpot provider scaffold for lead and customer workflows.", vec!["read contacts", "update deals", "log outreach"]),
        scaffolded_blueprint("salesforce", "Salesforce", "crm", "oauth", "Enterprise CRM and customer records.", "Salesforce provider scaffold for accounts, leads, and case workflows.", vec!["read leads", "update cases", "work with accounts"]),
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: oauth_fields_after(setup_field("subdomain", "Subdomain", false, "yourcompany")),
            ..scaffolded_blueprint("zendesk", "Zendesk", "support", "oauth", "Support tickets and inbox workflows.", "Zendesk provider scaffold for support-agent workflows and ticket updates.", vec!["read tickets", "reply to customers", "update support status"])
        },
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: vec![
                setup_field("secret_key", "Secret key", true, "Stripe secret key"),
                setup_field("webhook_secret", "Webhook secret", true, "Stripe webhook secret"),
            ],
            ..scaffolded_blueprint("stripe", "Stripe", "commerce", "api-key", "Payments, customers, and subscriptions.", "Stripe provider scaffold for finance and billing workflows.", vec!["read customers", "inspect subscriptions", "manage billing workflows"])
        },
        PlannedAppIntegrationBlueprint {
            owner_setup_fields: oauth_fields_after(setup_field("shop_domain", "Shop domain", false, "your-store.myshopify.com")),
            ..scaffolded_blueprint("shopify", "Shopify", "commerce", "oauth", "Products, orders, and storefront operations.", "Shopify provider scaffold for commerce ops and store data.", vec!["read orders", "manage products", "inspect store operations"])
        },
    ]
}

fn additional_scaffolded_integration_blueprints() -> Vec<PlannedAppIntegrationBlueprint> {
    vec![
        scaffolded_blueprint("gmail", "Gmail", "communication", "oauth", "Email search, drafting, and send workflows.", "Dedicated Gmail provider scaffold layered on top of the Google Workspace auth path.", vec!["search email", "draft replies", "send messages"]),
        scaffolded_blueprint("google-calendar", "Google Calendar", "calendar", "oauth", "Scheduling, availability, and event changes.", "Dedicated Google Calendar provider scaffold for calendar-native workflows.", vec!["find availability", "create events", "move meetings"]),
        scaffolded_blueprint("whatsapp-business", "WhatsApp Business", "communication", "api-key", "WhatsApp customer and personal messaging workflows.", "WhatsApp Business Cloud API scaffold for message sends, templates, and contact workflows.", vec!["send WhatsApp messages", "use approved templates", "notify contacts"]),
        scaffolded_blueprint("telegram", "Telegram", "communication", "api-key", "Bot chats, channel messages, and alerts.", "Telegram bot scaffold for lightweight chat automations.", vec!["send bot messages", "read updates", "route alerts"]),
        scaffolded_blueprint("linear", "Linear", "project-management", "oauth", "Issues, cycles, and product work.", "Linear provider scaffold for issue triage and roadmap workflows.", vec!["read issues", "create tasks", "update cycles"]),
        scaffolded_blueprint("asana", "Asana", "project-management", "oauth", "Projects, tasks, and team status.", "Asana provider scaffold for task and project operations.", vec!["create tasks", "update projects", "summarize work"]),
        scaffolded_blueprint("trello", "Trello", "project-management", "oauth", "Boards, cards, and checklists.", "Trello provider scaffold for board workflows.", vec!["move cards", "create checklists", "summarize boards"]),
        scaffolded_blueprint("monday", "Monday.com", "project-management", "api-key", "Boards, items, and team operations.", "Monday.com provider scaffold for board and item workflows.", vec!["read boards", "update items", "create tasks"]),
        scaffolded_blueprint("clickup", "ClickUp", "project-management", "oauth", "Tasks, docs, goals, and spaces.", "ClickUp provider scaffold for workspace task management.", vec!["create tasks", "update statuses", "search docs"]),
        scaffolded_blueprint("airtable", "Airtable", "database", "oauth", "Bases, tables, and lightweight apps.", "Airtable provider scaffold for structured records and automations.", vec!["read records", "create rows", "update tables"]),
        scaffolded_blueprint("postgres", "PostgreSQL", "database", "api-key", "Local or hosted relational data access.", "PostgreSQL connector scaffold for controlled query workflows.", vec!["run safe queries", "inspect schemas", "summarize tables"]),
        scaffolded_blueprint("mysql", "MySQL", "database", "api-key", "MySQL and MariaDB database workflows.", "MySQL connector scaffold for controlled data access.", vec!["inspect schemas", "run reports", "summarize rows"]),
        scaffolded_blueprint("mongodb", "MongoDB", "database", "api-key", "Collections, documents, and Atlas workflows.", "MongoDB provider scaffold for document database access.", vec!["search collections", "summarize documents", "update records"]),
        scaffolded_blueprint("supabase", "Supabase", "developer", "api-key", "Projects, tables, auth, and storage.", "Supabase provider scaffold for backend project workflows.", vec!["query tables", "inspect auth", "manage storage"]),
        scaffolded_blueprint("firebase", "Firebase", "developer", "api-key", "Firestore, auth, hosting, and functions.", "Firebase provider scaffold for app backend workflows.", vec!["read Firestore", "inspect auth", "manage deploys"]),
        scaffolded_blueprint("vercel", "Vercel", "developer", "api-key", "Deployments, projects, domains, and logs.", "Vercel provider scaffold for frontend deployment workflows.", vec!["read deploys", "inspect logs", "manage domains"]),
        scaffolded_blueprint("netlify", "Netlify", "developer", "api-key", "Sites, deploys, forms, and functions.", "Netlify provider scaffold for deployment workflows.", vec!["read deploys", "inspect forms", "manage sites"]),
        scaffolded_blueprint("gitlab", "GitLab", "developer", "oauth", "Repos, issues, pipelines, and merge requests.", "GitLab provider scaffold for developer workflows.", vec!["read repositories", "create issues", "inspect pipelines"]),
        scaffolded_blueprint("bitbucket", "Bitbucket", "developer", "oauth", "Repos, pull requests, and pipelines.", "Bitbucket provider scaffold for source control workflows.", vec!["read repos", "create pull requests", "inspect builds"]),
        scaffolded_blueprint("sentry", "Sentry", "observability", "api-key", "Errors, releases, and issue triage.", "Sentry provider scaffold for production debugging.", vec!["read issues", "summarize errors", "triage releases"]),
        scaffolded_blueprint("datadog", "Datadog", "observability", "api-key", "Metrics, logs, monitors, and incidents.", "Datadog provider scaffold for observability workflows.", vec!["query logs", "inspect monitors", "summarize incidents"]),
        scaffolded_blueprint("new-relic", "New Relic", "observability", "api-key", "APM, logs, traces, and alerts.", "New Relic provider scaffold for application monitoring.", vec!["inspect traces", "query logs", "summarize alerts"]),
        scaffolded_blueprint("pagerduty", "PagerDuty", "operations", "api-key", "Incidents, schedules, and escalation policies.", "PagerDuty provider scaffold for on-call operations.", vec!["read incidents", "check schedules", "route escalations"]),
        scaffolded_blueprint("google-drive", "Google Drive", "files", "oauth", "Drive files, folders, and sharing.", "Google Drive provider scaffold for document and file workflows.", vec!["search files", "read documents", "share folders"]),
        scaffolded_blueprint("box", "Box", "files", "oauth", "Enterprise files, folders, and sharing.", "Box provider scaffold for file workflows.", vec!["search files", "upload documents", "manage sharing"]),
        scaffolded_blueprint("onedrive", "OneDrive", "files", "oauth", "Microsoft file access and sharing.", "OneDrive provider scaffold layered on Microsoft Graph.", vec!["search files", "read documents", "share links"]),
        scaffolded_blueprint("google-sheets", "Google Sheets", "productivity", "oauth", "Spreadsheets, ranges, and reporting.", "Google Sheets provider scaffold for spreadsheet workflows.", vec!["read sheets", "update ranges", "create reports"]),
        scaffolded_blueprint("excel-online", "Excel Online", "productivity", "oauth", "Workbooks, tables, and calculations.", "Excel Online provider scaffold layered on Microsoft Graph.", vec!["read workbooks", "update tables", "create reports"]),
        scaffolded_blueprint("figma", "Figma", "design", "oauth", "Files, comments, components, and design handoff.", "Figma provider scaffold for product design workflows.", vec!["read files", "summarize comments", "inspect components"]),
        scaffolded_blueprint("canva", "Canva", "design", "oauth", "Design assets, templates, and exports.", "Canva provider scaffold for content workflows.", vec!["find designs", "create exports", "manage assets"]),
        scaffolded_blueprint("mailchimp", "Mailchimp", "marketing", "oauth", "Audiences, campaigns, and email marketing.", "Mailchimp provider scaffold for marketing operations.", vec!["read audiences", "draft campaigns", "inspect reports"]),
        scaffolded_blueprint("sendgrid", "SendGrid", "communication", "api-key", "Transactional email and templates.", "SendGrid provider scaffold for email delivery workflows.", vec!["send email", "manage templates", "inspect delivery"]),
        scaffolded_blueprint("intercom", "Intercom", "support", "oauth", "Customer conversations and support inbox.", "Intercom provider scaffold for support and success workflows.", vec!["read conversations", "reply to users", "summarize accounts"]),
        scaffolded_blueprint("freshdesk", "Freshdesk", "support", "api-key", "Support tickets and agent workflows.", "Freshdesk provider scaffold for ticket workflows.", vec!["read tickets", "reply to customers", "update status"]),
        scaffolded_blueprint("quickbooks", "QuickBooks", "finance", "oauth", "Invoices, customers, and accounting data.", "QuickBooks provider scaffold for finance workflows.", vec!["read invoices", "inspect customers", "summarize cashflow"]),
        scaffolded_blueprint("xero", "Xero", "finance", "oauth", "Accounting, invoices, and bank feeds.", "Xero provider scaffold for accounting workflows.", vec!["read invoices", "summarize accounts", "inspect bills"]),
        scaffolded_blueprint("plaid", "Plaid", "finance", "api-key", "Bank connections, balances, and transactions.", "Plaid provider scaffold for financial data workflows.", vec!["read balances", "classify transactions", "summarize spending"]),
        scaffolded_blueprint("paypal", "PayPal", "commerce", "oauth", "Payments, orders, and customer transactions.", "PayPal provider scaffold for commerce workflows.", vec!["read payments", "inspect orders", "summarize transactions"]),
        scaffolded_blueprint("woocommerce", "WooCommerce", "commerce", "api-key", "Store products, orders, and customers.", "WooCommerce provider scaffold for ecommerce operations.", vec!["read orders", "update products", "summarize store activity"]),
        scaffolded_blueprint("square", "Square", "commerce", "oauth", "Payments, catalog, customers, and locations.", "Square provider scaffold for retail workflows.", vec!["read payments", "inspect catalog", "summarize sales"]),
        scaffolded_blueprint("calendly", "Calendly", "calendar", "oauth", "Scheduling links, event types, and bookings.", "Calendly provider scaffold for booking workflows.", vec!["read bookings", "manage event types", "create scheduling links"]),
        scaffolded_blueprint("todoist", "Todoist", "productivity", "oauth", "Tasks, projects, labels, and reminders.", "Todoist provider scaffold for personal productivity.", vec!["create tasks", "read projects", "update reminders"]),
        scaffolded_blueprint("evernote", "Evernote", "knowledge", "oauth", "Notes, notebooks, and personal knowledge.", "Evernote provider scaffold for note workflows.", vec!["search notes", "create notes", "summarize notebooks"]),
        scaffolded_blueprint("readwise", "Readwise", "knowledge", "api-key", "Highlights, books, and review workflows.", "Readwise provider scaffold for learning and highlights.", vec!["read highlights", "sync notes", "build study cards"]),
        scaffolded_blueprint("rss", "RSS Feeds", "knowledge", "api-key", "Feeds, articles, and watchlists.", "RSS provider scaffold for local feed monitoring.", vec!["read feeds", "summarize articles", "track topics"]),
        scaffolded_blueprint("openweather", "OpenWeather", "data", "api-key", "Weather, forecasts, and alerts.", "OpenWeather provider scaffold for weather workflows.", vec!["get forecasts", "check alerts", "plan around weather"]),
        scaffolded_blueprint("google-maps", "Google Maps", "data", "api-key", "Places, routing, and local discovery.", "Google Maps provider scaffold for location workflows.", vec!["search places", "calculate routes", "inspect reviews"]),
        scaffolded_blueprint("yelp", "Yelp", "data", "api-key", "Local businesses, reviews, and recommendations.", "Yelp provider scaffold for local search workflows.", vec!["find businesses", "compare ratings", "summarize reviews"]),
        scaffolded_blueprint("spotify", "Spotify", "media", "oauth", "Music, playlists, and listening workflows.", "Spotify provider scaffold for media workflows.", vec!["read playlists", "create playlists", "search tracks"]),
        scaffolded_blueprint("youtube", "YouTube", "media", "oauth", "Videos, channels, playlists, and transcripts.", "YouTube provider scaffold for video workflows.", vec!["search videos", "summarize channels", "manage playlists"]),
        scaffolded_blueprint("zoom-recordings", "Zoom Recordings", "meetings", "oauth", "Meeting recordings and transcript workflows.", "Zoom recordings provider scaffold for post-meeting work.", vec!["find recordings", "summarize transcripts", "share recaps"]),
        scaffolded_blueprint("apple-calendar", "Apple Calendar", "calendar", "oauth", "iCloud calendar events and availability.", "Apple Calendar/iCloud scaffold for personal scheduling workflows.", vec!["read events", "create reminders", "check availability"]),
        scaffolded_blueprint("apple-reminders", "Apple Reminders", "productivity", "oauth", "Personal reminders, lists, and due dates.", "Apple Reminders scaffold for personal task capture.", vec!["create reminders", "read lists", "update due dates"]),
        scaffolded_blueprint("icloud-drive", "iCloud Drive", "files", "oauth", "iCloud files, folders, and document workflows.", "iCloud Drive scaffold for Apple file workflows.", vec!["search files", "read documents", "organize folders"]),
        scaffolded_blueprint("microsoft-teams", "Microsoft Teams", "collaboration", "oauth", "Teams channels, chats, and meeting recaps.", "Dedicated Teams scaffold layered on Microsoft Graph.", vec!["send channel messages", "summarize chats", "create meetings"]),
        scaffolded_blueprint("outlook-calendar", "Outlook Calendar", "calendar", "oauth", "Outlook scheduling, invites, and availability.", "Dedicated Outlook Calendar scaffold layered on Microsoft Graph.", vec!["find availability", "create events", "move meetings"]),
        scaffolded_blueprint("outlook-mail", "Outlook Mail", "communication", "oauth", "Outlook inbox, drafting, and sending.", "Dedicated Outlook Mail scaffold layered on Microsoft Graph.", vec!["search mail", "draft replies", "send messages"]),
        scaffolded_blueprint("microsoft-todo", "Microsoft To Do", "productivity", "oauth", "Lists, tasks, reminders, and daily planning.", "Microsoft To Do scaffold for task workflows.", vec!["create tasks", "read lists", "update reminders"]),
        scaffolded_blueprint("miro", "Miro", "design", "oauth", "Whiteboards, sticky notes, and workshop artifacts.", "Miro scaffold for collaborative board workflows.", vec!["read boards", "create sticky notes", "summarize workshops"]),
        scaffolded_blueprint("loom", "Loom", "media", "oauth", "Videos, transcripts, and async updates.", "Loom scaffold for video knowledge workflows.", vec!["find videos", "summarize transcripts", "share recaps"]),
        scaffolded_blueprint("typeform", "Typeform", "forms", "oauth", "Forms, responses, and survey workflows.", "Typeform scaffold for form and response operations.", vec!["read responses", "summarize surveys", "create forms"]),
        scaffolded_blueprint("google-forms", "Google Forms", "forms", "oauth", "Forms, quizzes, and response collection.", "Google Forms scaffold for form workflows.", vec!["read responses", "summarize answers", "create quizzes"]),
        scaffolded_blueprint("docusign", "DocuSign", "documents", "oauth", "Envelopes, signatures, and contract workflows.", "DocuSign scaffold for e-signature operations.", vec!["send envelopes", "check status", "summarize contracts"]),
        scaffolded_blueprint("panda-doc", "PandaDoc", "documents", "api-key", "Proposals, quotes, and document approvals.", "PandaDoc scaffold for sales document workflows.", vec!["create proposals", "check approvals", "summarize documents"]),
        scaffolded_blueprint("greenhouse", "Greenhouse", "hr", "api-key", "Candidates, jobs, and hiring pipelines.", "Greenhouse scaffold for recruiting workflows.", vec!["read candidates", "update stages", "summarize pipelines"]),
        scaffolded_blueprint("lever", "Lever", "hr", "api-key", "Recruiting pipelines and candidate feedback.", "Lever scaffold for hiring workflows.", vec!["read opportunities", "summarize feedback", "update candidates"]),
        scaffolded_blueprint("workday", "Workday", "hr", "oauth", "HR, finance, and workforce records.", "Workday scaffold for enterprise HR workflows.", vec!["read worker records", "summarize requests", "route approvals"]),
        scaffolded_blueprint("bamboohr", "BambooHR", "hr", "api-key", "People data, time off, and HR workflows.", "BambooHR scaffold for HR operations.", vec!["read employees", "check time off", "summarize HR data"]),
        scaffolded_blueprint("rippling", "Rippling", "hr", "oauth", "Employee systems, devices, and app access.", "Rippling scaffold for people operations workflows.", vec!["read employee data", "inspect app access", "summarize changes"]),
        scaffolded_blueprint("aws", "AWS", "cloud", "api-key", "Cloud resources, logs, billing, and operations.", "AWS scaffold for cloud administration workflows.", vec!["inspect resources", "query logs", "summarize costs"]),
        scaffolded_blueprint("azure", "Azure", "cloud", "oauth", "Azure resources, Entra ID, logs, and billing.", "Azure scaffold for Microsoft cloud operations.", vec!["inspect resources", "query logs", "summarize costs"]),
        scaffolded_blueprint("google-cloud", "Google Cloud", "cloud", "oauth", "GCP projects, logs, billing, and operations.", "Google Cloud scaffold for cloud administration workflows.", vec!["inspect projects", "query logs", "summarize billing"]),
        scaffolded_blueprint("cloudflare", "Cloudflare", "cloud", "api-key", "DNS, security, workers, and analytics.", "Cloudflare scaffold for edge and DNS workflows.", vec!["manage DNS", "inspect analytics", "update workers"]),
        scaffolded_blueprint("digitalocean", "DigitalOcean", "cloud", "api-key", "Droplets, apps, databases, and billing.", "DigitalOcean scaffold for infrastructure workflows.", vec!["inspect droplets", "manage apps", "summarize usage"]),
        scaffolded_blueprint("kubernetes", "Kubernetes", "operations", "api-key", "Clusters, workloads, pods, and services.", "Kubernetes scaffold for cluster operations.", vec!["inspect pods", "summarize deployments", "check services"]),
        scaffolded_blueprint("docker-hub", "Docker Hub", "developer", "api-key", "Images, repositories, and container publishing.", "Docker Hub scaffold for container workflows.", vec!["read repositories", "inspect tags", "summarize images"]),
        scaffolded_blueprint("npm", "npm", "developer", "api-key", "Packages, versions, and publishing workflows.", "npm scaffold for package operations.", vec!["inspect packages", "check versions", "manage publishing"]),
        scaffolded_blueprint("pypi", "PyPI", "developer", "api-key", "Python packages, releases, and metadata.", "PyPI scaffold for Python package workflows.", vec!["inspect releases", "check versions", "manage publishing"]),
        scaffolded_blueprint("cargo-registry", "Cargo Registry", "developer", "api-key", "Rust crates, releases, and publishing.", "Cargo registry scaffold for Rust package workflows.", vec!["inspect crates", "check versions", "manage publishing"]),
        scaffolded_blueprint("linkedin", "LinkedIn", "social", "oauth", "Professional profiles, posts, and outreach.", "LinkedIn scaffold for professional network workflows.", vec!["draft posts", "summarize profiles", "log outreach"]),
        scaffolded_blueprint("x-twitter", "X / Twitter", "social", "oauth", "Posts, mentions, search, and social listening.", "X scaffold for social media workflows.", vec!["search posts", "draft updates", "summarize mentions"]),
        scaffolded_blueprint("reddit", "Reddit", "social", "oauth", "Subreddits, posts, comments, and community research.", "Reddit scaffold for community workflows.", vec!["search posts", "summarize threads", "draft replies"]),
        scaffolded_blueprint("facebook-pages", "Facebook Pages", "social", "oauth", "Pages, comments, posts, and audience workflows.", "Facebook Pages scaffold for social operations.", vec!["read comments", "draft posts", "summarize engagement"]),
        scaffolded_blueprint("instagram-business", "Instagram Business", "social", "oauth", "Business posts, comments, and insights.", "Instagram Business scaffold for social workflows.", vec!["read insights", "draft captions", "summarize comments"]),
    ]
}

pub(crate) fn planned_app_integration_blueprints() -> Vec<PlannedAppIntegrationBlueprint> {
    let mut blueprints = main_integration_blueprints();
    blueprints.extend(additional_scaffolded_integration_blueprints());
    blueprints
}

fn integration_owner_field_present(db: &db::Db, integration_id: &str, field_key: &str) -> bool {
    load_nonempty_setting(db, &integration_owner_setting_key(integration_id, field_key)).is_some()
        || match (integration_id, field_key) {
            ("spotify", "client_id") => packaged("SPOTIFY_CLIENT_ID").is_some(),
            ("spotify", "client_secret") => packaged("SPOTIFY_CLIENT_SECRET").is_some(),
            _ => false,
        }
}

/// The planned services that are not among the working ones of `connection_list`.
pub(crate) fn build_planned_app_integrations(db: &db::Db) -> Vec<AppIntegrationStatus> {
    const LISTED_ELSEWHERE: &[&str] = &[
        "microsoft-365", "slack", "github", "notion", "dropbox", "apple-calendar", "apple-reminders", "icloud-drive", "apple-icloud",
    ];
    planned_app_integration_blueprints()
        .into_iter()
        .filter(|blueprint| !LISTED_ELSEWHERE.contains(&blueprint.id))
        .map(|blueprint| {
            let owner_setup_complete = !blueprint.requires_owner_setup
                || blueprint
                    .owner_setup_fields
                    .iter()
                    .all(|field| !field.required || integration_owner_field_present(db, blueprint.id, &field.key));
            let (status, detail) = if owner_setup_complete {
                ("scaffolded", format!("{} Owner setup is saved for this provider, but user-facing actions are not wired yet.", blueprint.detail))
            } else {
                ("planned", blueprint.detail.to_string())
            };
            AppIntegrationStatus {
                status: status.to_string(),
                requires_owner_setup: blueprint.requires_owner_setup,
                owner_setup_complete,
                user_sign_in_required: blueprint.user_sign_in_required,
                owner_setup_fields: blueprint.owner_setup_fields,
                ..on_this_pc(blueprint.id, blueprint.title, blueprint.category, blueprint.auth_kind, blueprint.summary, detail, &blueprint.supported_actions)
            }
        })
        .collect()
}

pub(crate) fn known_planned_integration_field_keys(integration_id: &str) -> Option<Vec<String>> {
    planned_app_integration_blueprints()
        .into_iter()
        .find(|blueprint| blueprint.id == integration_id)
        .map(|blueprint| {
            blueprint
                .owner_setup_fields
                .into_iter()
                .map(|field| field.key)
                .collect()
        })
}

// --- The list in Settings ----------------------------------------------------------------------

/// What works without an account or an owner's key.
fn on_this_pc(
    id: &str,
    title: &str,
    category: &str,
    auth_kind: &str,
    summary: &str,
    detail: impl Into<String>,
    actions: &[&str],
) -> AppIntegrationStatus {
    AppIntegrationStatus {
        id: id.to_string(),
        title: title.to_string(),
        category: category.to_string(),
        status: String::new(),
        auth_kind: auth_kind.to_string(),
        summary: summary.to_string(),
        detail: detail.into(),
        connected_account: None,
        remembered_on_device: false,
        requires_owner_setup: false,
        owner_setup_complete: true,
        user_sign_in_required: false,
        owner_setup_fields: Vec::new(),
        supported_actions: actions.iter().map(|action| action.to_string()).collect(),
    }
}

impl AppIntegrationStatus {
    fn ready(self, ready: bool) -> Self {
        Self { status: if ready { "ready" } else { "partial" }.to_string(), ..self }
    }

    /// One the owner sets up once, `packaged` when that is done, and the person signs in to.
    fn with_account(self, packaged: bool, connected_account: Option<String>, remembered_on_device: bool) -> Self {
        Self {
            connected_account,
            remembered_on_device,
            requires_owner_setup: !packaged,
            owner_setup_complete: packaged,
            user_sign_in_required: true,
            ..self
        }
    }
}

/// The status of every account, read together.
pub(crate) struct Accounts {
    google: GoogleWorkspaceStatus,
    microsoft: Microsoft365Status,
    github: GitHubStatus,
    notion: NotionStatus,
    dropbox: DropboxStatus,
    slack: SlackStatus,
    apple: AppleICloudStatus,
}

impl Accounts {
    pub(crate) fn from_db(db: &db::Db) -> Self {
        Self {
            google: build_google_workspace_status_from_db(db),
            microsoft: build_microsoft_365_status_from_db(db),
            github: build_github_status_from_db(db),
            notion: build_notion_status_from_db(db),
            dropbox: build_dropbox_status_from_db(db),
            slack: build_slack_status_from_db(db),
            apple: build_apple_icloud_status_from_db(db),
        }
    }
}

/// What this PC and the person allow, for the entries that need no account.
pub(crate) struct Allowed {
    pub(crate) desktop: bool,
    pub(crate) browser: bool,
    pub(crate) files: bool,
    pub(crate) outbound: bool,
    /// A model that can click and type in Windows apps is on this PC.
    pub(crate) uia_model: bool,
}

pub(crate) fn connection_list(
    accounts: &Accounts,
    allowed: &Allowed,
    obsidian: &db::ObsidianVaultConfig,
    obsidian_syncs_itself: bool,
) -> Vec<AppIntegrationStatus> {
    let Accounts { google, microsoft, github, notion, dropbox, slack, apple } = accounts;
    let notion_packaged = notion.client_id_configured && notion.client_secret_configured;
    let dropbox_packaged = dropbox.client_id_configured && dropbox.client_secret_configured;
    vec![
        on_this_pc(
            "microsoft-365", "Microsoft 365", "workspace", "microsoft-sign-in",
            "One Microsoft sign-in for Outlook mail and Calendar.",
            if microsoft.signed_in {
                "GreenCube can reuse the connected Microsoft 365 account for Outlook mail and calendar actions in the background."
            } else if microsoft.client_id_configured {
                "Microsoft 365 sign-in is wired for this build, but no user account is connected yet."
            } else {
                "This build still needs the owner-level Microsoft app configuration before users can sign in."
            },
            &["send Outlook mail", "read calendar events", "create calendar events"],
        )
        .ready(microsoft.mail_ready && microsoft.calendar_ready)
        .with_account(microsoft.client_id_configured, microsoft.account_email.clone(), microsoft.remembered_on_device),
        AppIntegrationStatus {
            user_sign_in_required: false,
            ..on_this_pc(
                "slack", "Slack", "collaboration", "workspace-bot-token",
                "Remembered Slack workspace access for channels and messages.",
                if let Some(workspace_name) = slack.workspace_name.as_deref() {
                    format!("GreenCube can use the remembered Slack workspace {workspace_name} to browse visible channels and post messages in the background.")
                } else if slack.bot_token_configured {
                    "A Slack bot token is packaged for this build. Click Connect Slack workspace once to validate it; end users do not need to paste tokens.".to_string()
                } else if slack.client_id_configured || slack.client_secret_configured || slack.signing_secret_configured {
                    "Slack app metadata is packaged, but live channel actions need a bot token. Add slack_bot_token to the owner config before shipping.".to_string()
                } else {
                    "Slack setup is owner-only: create a Slack app, install it to a workspace, grant channel list and message scopes, then package slack_bot_token.".to_string()
                },
                &["list visible Slack channels", "send Slack messages", "post into installed workspace channels"],
            )
            .ready(slack.message_ready && slack.connected_at.is_some())
            .with_account(slack.bot_token_configured, slack.workspace_name.clone(), slack.remembered_on_device)
        },
        on_this_pc(
            "github", "GitHub", "developer", "github-device-flow",
            "One GitHub sign-in for repositories and issue workflows.",
            if let Some(login) = github.account_login.as_deref() {
                format!("GreenCube can reuse the connected GitHub account {login} for repository lookup and issue creation in the background.")
            } else if github.client_id_configured {
                "GitHub sign-in is wired for this build, but no GitHub account is connected yet.".to_string()
            } else {
                "This build still needs the owner-level GitHub OAuth app client ID before users can sign in.".to_string()
            },
            &["list repositories", "create issues", "future pull request workflows"],
        )
        .ready(github.repo_ready && github.issue_ready)
        .with_account(github.client_id_configured, github.account_login.clone(), github.remembered_on_device),
        on_this_pc(
            "notion", "Notion", "knowledge", "notion-sign-in",
            "One Notion sign-in for docs search and page creation.",
            if let Some(workspace_name) = notion.workspace_name.as_deref() {
                format!("GreenCube can reuse the connected Notion workspace {workspace_name} for page search and page creation in the background.")
            } else if notion_packaged {
                "Notion sign-in is wired for this build, but no Notion workspace is connected yet.".to_string()
            } else {
                "This build still needs the owner-level Notion OAuth app configuration before users can sign in.".to_string()
            },
            &["search Notion pages", "create Notion pages", "future markdown page updates"],
        )
        .ready(notion.search_ready && notion.page_create_ready)
        .with_account(notion_packaged, notion.account_name.clone().or_else(|| notion.workspace_name.clone()), notion.remembered_on_device),
        on_this_pc(
            "dropbox", "Dropbox", "files", "dropbox-sign-in",
            "One Dropbox sign-in for cloud file browsing and text uploads.",
            if let Some(account_name) = dropbox.account_name.as_deref() {
                format!("GreenCube can reuse the connected Dropbox account {account_name} for file listing and text uploads in the background.")
            } else if dropbox_packaged {
                "Dropbox sign-in is wired for this build, but no Dropbox account is connected yet.".to_string()
            } else {
                "This build still needs the owner-level Dropbox OAuth app configuration before users can sign in.".to_string()
            },
            &["list Dropbox files", "search Dropbox files", "upload text files"],
        )
        .ready(dropbox.file_list_ready && dropbox.upload_ready)
        .with_account(dropbox_packaged, dropbox.account_email.clone().or_else(|| dropbox.account_name.clone()), dropbox.remembered_on_device),
        on_this_pc(
            "google-workspace", "Google Workspace", "workspace", "google-sign-in",
            "One Google sign-in for Gmail and Calendar.",
            if google.signed_in {
                "GreenCube can reuse the connected Google account for Gmail and Calendar actions in the background."
            } else if google.client_id_configured {
                "Google sign-in is wired for this build, but no user account is connected yet."
            } else {
                "This build still needs the owner-level Google OAuth app configuration before users can sign in."
            },
            &["send Gmail messages", "read calendar events", "create calendar events"],
        )
        .ready(google.gmail_ready && google.calendar_ready)
        .with_account(google.client_id_configured, google.account_email.clone(), google.remembered_on_device),
        AppIntegrationStatus {
            requires_owner_setup: !google.places_ready,
            owner_setup_complete: google.places_ready,
            ..on_this_pc(
                "google-places", "Google Places", "maps", "owner-api-key",
                "Nearby place and restaurant search.",
                if google.places_ready {
                    "The build has a Places key, so nearby search can run for all users without another sign-in."
                } else {
                    "Google Places is no-login for users. Enable Places API in Google Cloud, restrict the key, then package places_api_key or GREENCUBE_GOOGLE_PLACES_API_KEY."
                },
                &["find nearby restaurants", "lookup local businesses", "resolve place details"],
            )
            .ready(google.places_ready)
        },
        desktop_entry(allowed),
        AppIntegrationStatus {
            // Apple supplies no app-level OAuth client for these protocols. The Apple ID/app
            // password belong to the user, not the app owner, so this must not appear as a
            // packaged-build blocker.
            connected_account: apple.account_email.clone().filter(|_| apple.signed_in),
            remembered_on_device: apple.remembered_on_device,
            user_sign_in_required: !apple.signed_in,
            ..on_this_pc(
                "apple-icloud", "Apple / iCloud", "workspace",
                if !apple.signed_in && apple.native_macos_available { "macos-native" } else { "icloud-app-password" },
                "iCloud Mail, Calendar, Contacts, and Reminders.",
                if apple.signed_in {
                    "GreenCube validated this account separately against iCloud Calendar, Contacts, and Mail. Calendar and Reminders use CalDAV, Contacts uses CardDAV, and Mail headers are read through IMAP. iCloud Drive and protocol-based mail sending are not enabled."
                } else if apple.apple_id_configured || apple.app_specific_password_configured {
                    "Apple/iCloud credentials exist but have not passed the current Calendar, Contacts, and Mail validation. Reconnect the account before enabling iCloud-backed actions."
                } else if apple.native_macos_available {
                    "The native Apple Mail adapter is present on this Mac, but GreenCube does not assume that Mail is configured or that Automation permission was granted. Connect iCloud with an app-specific password to enable verified read and calendar/reminder actions."
                } else {
                    "Connect with an Apple ID plus an app-specific password. GreenCube validates Calendar, Contacts, and Mail before it stores the connection."
                },
                if apple.native_macos_available {
                    &[
                        "read recent iCloud Mail headers via IMAP after account connection",
                        "read and create iCloud Calendar events via CalDAV",
                        "read iCloud Contacts via CardDAV",
                        "read and create iCloud Reminders via CalDAV",
                        "native Apple Mail sending adapter present but not auto-approved",
                    ]
                } else {
                    &[
                        "read recent iCloud Mail headers via IMAP",
                        "read and create iCloud Calendar events via CalDAV",
                        "read iCloud Contacts via CardDAV",
                        "read and create iCloud Reminders via CalDAV",
                    ]
                },
            )
            .ready(apple.mail_ready && apple.calendar_ready && apple.contacts_ready && apple.reminders_ready)
        },
        on_this_pc(
            "browser-automation", "Browser automation", "desktop", "local-permission",
            "Background live search, page reading, and gated browser actions.",
            if allowed.browser {
                "Background live search is available, and explicit browser actions are approved for this device."
            } else {
                "Background live search works without opening a browser tab. Explicit browser automation is still gated in Admin settings."
            },
            &["search the web", "fetch pages in the background", "open the system browser for sign-in", "permission-gated visible browser workflows"],
        )
        .ready(allowed.browser),
        on_this_pc(
            "filesystem", "Local files", "files", "local-permission",
            "Read and write local files on this PC.",
            if allowed.files {
                "Local file workflows are approved for this device."
            } else {
                "Local file read/write automation is still gated in Admin settings."
            },
            &["read text files", "write text files", "browse folders"],
        )
        .ready(allowed.files),
        AppIntegrationStatus {
            remembered_on_device: true,
            ..on_this_pc(
                "obsidian", "Obsidian", "knowledge", "local-folder",
                "Vault sync and memory import from local markdown notes.",
                match obsidian.vault_path.as_deref() {
                    Some(vault_path) => format!(
                        "Connected to the local vault at {vault_path} with {} synced note{}{}.",
                        obsidian.note_count,
                        if obsidian.note_count == 1 { "" } else { "s" },
                        if obsidian_syncs_itself { " Auto-sync is active." } else { "" }
                    ),
                    None => "No Obsidian vault is connected yet on this device.".to_string(),
                },
                &["sync markdown notes", "import memories", "rescan vault content"],
            )
            .ready(obsidian.vault_path.is_some())
        },
        on_this_pc(
            "outbound-actions", "Generic outbound actions", "automation", "local-permission",
            "Non-Google side effects like generic submissions and external actions.",
            if allowed.outbound {
                "Generic outbound actions are approved for this device."
            } else {
                "Non-Google external side effects are still gated in Admin settings."
            },
            &["future form submissions", "external action workflows"],
        )
        .ready(allowed.outbound),
    ]
}

/// Opening and using this PC's own apps: by clicking and typing on Windows only.
fn desktop_entry(allowed: &Allowed) -> AppIntegrationStatus {
    const ELSEWHERE: &[&str] = &["open local desktop surfaces", "run approved local shell commands", "list and manage approved files"];
    if cfg!(target_os = "windows") {
        on_this_pc(
            "windows-desktop", "Windows desktop apps", "desktop", "local-permission",
            "Desktop app-use through Windows UI automation.",
            if !allowed.uia_model {
                "GreenCube needs a downloaded chat model before UIA app control can run on this machine."
            } else if !allowed.desktop {
                "The local desktop-control permission is still gated in Admin settings."
            } else {
                "Windows desktop control is ready for supported local apps like Notepad, Calculator, Explorer, and Settings."
            },
            &["open local apps", "click UI controls", "type into apps", "read UI text"],
        )
        .ready(allowed.desktop && allowed.uia_model)
    } else if cfg!(target_os = "macos") {
        on_this_pc(
            "macos-local-tools", "macOS local tools", "desktop", "local-permission",
            "Open Finder, Terminal, and browser surfaces and run approved local commands.",
            if allowed.desktop {
                "Approved Finder, Terminal, browser, and shell actions are available. UI clicking and typing automation remains Windows-only."
            } else {
                "Local macOS actions are still gated in Admin settings. UI clicking and typing automation is not included in this build."
            },
            ELSEWHERE,
        )
        .ready(allowed.desktop)
    } else {
        on_this_pc(
            "desktop-local-tools", "Local desktop tools", "desktop", "local-permission",
            "Open local desktop surfaces and run approved local commands.",
            if allowed.desktop {
                "Approved local surface and shell actions are available; UI automation is not included on this platform."
            } else {
                "Local desktop actions are still gated in Admin settings."
            },
            ELSEWHERE,
        )
        .ready(allowed.desktop)
    }
}
