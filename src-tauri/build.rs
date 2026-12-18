use std::{
    env, fs,
    path::{Path, PathBuf},
};

const TAURI_HANDLER_MARKER: &str = "tauri::generate_handler![";

fn parse_tauri_command_names(path: &Path) -> Vec<String> {
    let source = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("Failed to read {}: {error}", path.display()));
    let body_start = source
        .find(TAURI_HANDLER_MARKER)
        .map(|index| index + TAURI_HANDLER_MARKER.len())
        .unwrap_or_else(|| {
            panic!(
                "Could not find the Tauri command handler in {}",
                path.display()
            )
        });
    let body_end = source[body_start..]
        .find("])")
        .map(|index| body_start + index)
        .unwrap_or_else(|| {
            panic!(
                "Could not find the end of the Tauri command handler in {}",
                path.display()
            )
        });

    let mut commands = Vec::new();
    for entry in source[body_start..body_end].split(',') {
        let entry = entry
            .lines()
            .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
            .collect::<String>();
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let command = entry
            .rsplit("::")
            .next()
            .map(str::trim)
            .filter(|name| {
                !name.is_empty()
                    && name
                        .chars()
                        .all(|character| character == '_' || character.is_ascii_alphanumeric())
            })
            .unwrap_or_else(|| panic!("Unsupported Tauri command entry `{entry}`"));
        if commands.iter().any(|existing| existing == command) {
            panic!("Duplicate Tauri command `{command}` in {}", path.display());
        }
        commands.push(command.to_string());
    }

    if commands.is_empty() {
        panic!("The Tauri command handler in {} is empty", path.display());
    }
    commands
}

fn toml_string(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    )
}

fn write_local_app_command_permission(commands: &[String]) -> &'static str {
    let output_root = PathBuf::from(
        env::var_os("OUT_DIR").expect("Cargo did not provide an OUT_DIR for the Tauri ACL"),
    )
    .join("greencube-app-permissions");
    fs::create_dir_all(&output_root).unwrap_or_else(|error| {
        panic!(
            "Failed to create the generated Tauri permission folder {}: {error}",
            output_root.display()
        )
    });

    let permission_path = output_root.join("main-window-commands.toml");
    let allowed = commands
        .iter()
        .map(|command| format!("  {}", toml_string(command)))
        .collect::<Vec<_>>()
        .join(",\n");
    let contents = format!(
        "# Generated from src/lib.rs by build.rs. Do not edit.\n\
         [[permission]]\n\
         identifier = \"main-window-commands\"\n\
         description = \"Allows GreenCube's local application UI to call its registered commands.\"\n\
         commands.allow = [\n{allowed}\n]\n"
    );
    let unchanged = fs::read_to_string(&permission_path)
        .map(|current| current == contents)
        .unwrap_or(false);
    if !unchanged {
        fs::write(&permission_path, contents).unwrap_or_else(|error| {
            panic!(
                "Failed to write the generated Tauri permission {}: {error}",
                permission_path.display()
            )
        });
    }

    let pattern = output_root.join("*.toml").to_string_lossy().into_owned();
    Box::leak(pattern.into_boxed_str())
}

// No connected apps ship (see CONNECTED_APPS_IN_THIS_RELEASE in releaseScope.ts
// and CONNECTOR_ACTIONS_READY in commands.rs). Keeping this static prevents a CI
// environment variable from accidentally packaging integration metadata.
const NON_CORE_RELEASE_FEATURES_ENABLED: bool = false;

fn load_nonempty_env(keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn load_config_value(path: &Path, key: &str) -> Option<String> {
    if !path.exists() {
        return None;
    }

    let contents = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("Failed to read {}: {error}", path.display()));
    let parsed: serde_json::Value = serde_json::from_str(&contents)
        .unwrap_or_else(|error| panic!("Failed to parse {} as JSON: {error}", path.display()));

    parsed
        .get(key)
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn emit_embedded_google_setting(name: &str, value: Option<String>) {
    // The Gmail sign-in of the email agent ships in every build (Hector, 15 Nov): its client ID
    // is public application metadata. So is the secret of a Google "Desktop app" client: Google
    // documents that an installed app cannot keep it secret, and PKCE is what protects the sign-in
    // (Google refuses the code exchange without it). Only this one secret may ship, and
    // scripts/check-no-secrets.mjs still blocks every other Google client secret.
    const GMAIL_AGENT_SETTINGS: &[&str] = &["GREENCUBE_EMBEDDED_GMAIL_CLIENT_ID", "GREENCUBE_EMBEDDED_GMAIL_CLIENT_SECRET"];
    if GMAIL_AGENT_SETTINGS.contains(&name) {
        if let Some(value) = value.filter(|v| v.len() <= 4096 && !v.chars().any(char::is_control)) {
            println!("cargo:rustc-env={name}={value}");
        }
        return;
    }
    if !NON_CORE_RELEASE_FEATURES_ENABLED {
        return;
    }
    // A desktop binary is inspectable, so never compile OAuth secrets, bot
    // tokens, signing secrets, or server API tokens into it. Keep this as an
    // explicit allowlist of public application metadata. The Places key is an
    // existing deliberately packaged, provider-restricted client key.
    const PUBLIC_EMBEDDED_SETTINGS: &[&str] = &[
        "GREENCUBE_EMBEDDED_GOOGLE_CLIENT_ID",
        "GREENCUBE_EMBEDDED_GOOGLE_PLACES_API_KEY",
        "GREENCUBE_EMBEDDED_MICROSOFT_365_TENANT_ID",
        "GREENCUBE_EMBEDDED_MICROSOFT_365_CLIENT_ID",
        "GREENCUBE_EMBEDDED_GITHUB_CLIENT_ID",
        "GREENCUBE_EMBEDDED_NOTION_CLIENT_ID",
        "GREENCUBE_EMBEDDED_DROPBOX_CLIENT_ID",
        "GREENCUBE_EMBEDDED_SLACK_CLIENT_ID",
        "GREENCUBE_EMBEDDED_SPOTIFY_CLIENT_ID",
    ];
    if !PUBLIC_EMBEDDED_SETTINGS.contains(&name) {
        return;
    }
    if let Some(value) = value {
        // Build-script directives are line based. Reject control characters so
        // a malformed environment/config value cannot inject another directive.
        if value.len() > 4096 || value.chars().any(char::is_control) {
            return;
        }
        println!("cargo:rustc-env={name}={value}");
    }
}

fn main() {
    let config_path = Path::new("google_workspace.config.json");
    let command_source_path = Path::new("src/lib.rs");

    println!("cargo:rerun-if-changed={}", config_path.display());
    println!("cargo:rerun-if-changed={}", command_source_path.display());
    for key in [
        "GREENCUBE_GOOGLE_CLIENT_ID",
        "GOOGLE_CLIENT_ID",
        "GREENCUBE_GOOGLE_PLACES_API_KEY",
        "GOOGLE_PLACES_API_KEY",
        "GREENCUBE_GOOGLE_MAPS_API_KEY",
        "GOOGLE_MAPS_API_KEY",
        "GREENCUBE_MICROSOFT_365_TENANT_ID",
        "MICROSOFT_365_TENANT_ID",
        "GREENCUBE_MICROSOFT_365_CLIENT_ID",
        "MICROSOFT_365_CLIENT_ID",
        "GREENCUBE_GITHUB_CLIENT_ID",
        "GITHUB_CLIENT_ID",
        "GREENCUBE_NOTION_CLIENT_ID",
        "NOTION_CLIENT_ID",
        "GREENCUBE_DROPBOX_CLIENT_ID",
        "DROPBOX_CLIENT_ID",
        "GREENCUBE_SLACK_CLIENT_ID",
        "SLACK_CLIENT_ID",
        "GREENCUBE_SPOTIFY_CLIENT_ID",
        "SPOTIFY_CLIENT_ID",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
    }

    for key in ["GREENCUBE_GMAIL_CLIENT_ID", "GREENCUBE_GMAIL_CLIENT_SECRET"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let gmail_config = Path::new("gmail_agent.config.json");
    println!("cargo:rerun-if-changed={}", gmail_config.display());
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_GMAIL_CLIENT_ID",
        load_nonempty_env(&["GREENCUBE_GMAIL_CLIENT_ID"]).or_else(|| load_config_value(gmail_config, "client_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_GMAIL_CLIENT_SECRET",
        load_nonempty_env(&["GREENCUBE_GMAIL_CLIENT_SECRET"]).or_else(|| load_config_value(gmail_config, "client_secret")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_GOOGLE_CLIENT_ID",
        load_nonempty_env(&["GREENCUBE_GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_ID"])
            .or_else(|| load_config_value(config_path, "client_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_GOOGLE_PLACES_API_KEY",
        load_nonempty_env(&[
            "GREENCUBE_GOOGLE_PLACES_API_KEY",
            "GOOGLE_PLACES_API_KEY",
            "GREENCUBE_GOOGLE_MAPS_API_KEY",
            "GOOGLE_MAPS_API_KEY",
        ])
        .or_else(|| load_config_value(config_path, "places_api_key")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_MICROSOFT_365_TENANT_ID",
        load_nonempty_env(&[
            "GREENCUBE_MICROSOFT_365_TENANT_ID",
            "MICROSOFT_365_TENANT_ID",
        ])
        .or_else(|| load_config_value(config_path, "microsoft_365_tenant_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_MICROSOFT_365_CLIENT_ID",
        load_nonempty_env(&[
            "GREENCUBE_MICROSOFT_365_CLIENT_ID",
            "MICROSOFT_365_CLIENT_ID",
        ])
        .or_else(|| load_config_value(config_path, "microsoft_365_client_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_GITHUB_CLIENT_ID",
        load_nonempty_env(&["GREENCUBE_GITHUB_CLIENT_ID", "GITHUB_CLIENT_ID"])
            .or_else(|| load_config_value(config_path, "github_client_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_NOTION_CLIENT_ID",
        load_nonempty_env(&["GREENCUBE_NOTION_CLIENT_ID", "NOTION_CLIENT_ID"])
            .or_else(|| load_config_value(config_path, "notion_client_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_DROPBOX_CLIENT_ID",
        load_nonempty_env(&["GREENCUBE_DROPBOX_CLIENT_ID", "DROPBOX_CLIENT_ID"])
            .or_else(|| load_config_value(config_path, "dropbox_client_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_SLACK_CLIENT_ID",
        load_nonempty_env(&["GREENCUBE_SLACK_CLIENT_ID", "SLACK_CLIENT_ID"])
            .or_else(|| load_config_value(config_path, "slack_client_id")),
    );
    emit_embedded_google_setting(
        "GREENCUBE_EMBEDDED_SPOTIFY_CLIENT_ID",
        load_nonempty_env(&["GREENCUBE_SPOTIFY_CLIENT_ID", "SPOTIFY_CLIENT_ID"])
            .or_else(|| load_config_value(config_path, "spotify_client_id")),
    );

    // Tauri only enforces ACLs for application commands when an app manifest
    // exists. Generate one permission from the exact generate_handler! list so
    // local app pages keep working while remote/srcdoc preview frames are
    // denied every custom command by origin. Keeping the handler as the source
    // of truth also makes adding a command fail-safe instead of relying on a
    // second hand-maintained list.
    let commands = parse_tauri_command_names(command_source_path);
    let permission_pattern = write_local_app_command_permission(&commands);
    // The Windows manifest (Common Controls v6) is embedded by the linker for
    // every program rather than by tauri-build for the app alone: test
    // programs got none, so Windows gave them the old Common Controls, which
    // lack TaskDialogIndirect. Since web answers open a hidden window that
    // import is linked in, and every test program died at start
    // (STATUS_ENTRYPOINT_NOT_FOUND). Same manifest as tauri-build's default.
    let windows = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
        tauri_build::WindowsAttributes::new_without_app_manifest()
    } else {
        tauri_build::WindowsAttributes::new()
    };
    let attributes = tauri_build::Attributes::new()
        .windows_attributes(windows)
        .app_manifest(tauri_build::AppManifest::new().permissions_path_pattern(permission_pattern));
    tauri_build::try_build(attributes)
        .unwrap_or_else(|error| panic!("Failed to build the Tauri application: {error}"));
}
