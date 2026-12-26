use std::path::Path;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    WindowEvent,
};

// The computer-use surface is gated behind the `computer-use` Cargo feature,
// which is OFF for every shipped build — see the feature comment in Cargo.toml.
// It is not enough to disable the feature at runtime: an antivirus reads the
// binary's imports, not our flags, and screen capture plus synthetic input is
// what a trojan looks like.
#[cfg(feature = "computer-use")]
pub mod agent;
pub mod agent_common;
pub mod google_drive;
pub mod mail_accounts;
pub mod agent_core;
pub mod exonyms;
pub mod connector_media;
pub mod connector_booking;
pub mod connector_pc;
pub mod mcp_client;
pub mod agent_kv_cache;

#[cfg(all(windows, feature = "computer-use"))]
pub mod agent_uia;

#[cfg(all(not(windows), feature = "computer-use"))]
pub mod agent_uia {
    use serde::Serialize;
    use std::sync::{atomic::AtomicBool, Arc};
    use tauri::AppHandle;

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

    pub fn run_session(
        task: String,
        _app: AppHandle,
        _kill_switch: Arc<AtomicBool>,
        _background: bool,
    ) -> SessionOutcome {
        SessionOutcome::Error(format!(
            "Windows UI Automation computer-use is only available on Windows. Task was not run: {task}"
        ))
    }
}

#[cfg(all(windows, feature = "computer-use"))]
pub mod app_launch;

#[cfg(all(not(windows), feature = "computer-use"))]
pub mod app_launch {}

pub mod audio;
pub mod automation_delivery;
pub mod autotuner;
pub mod benchmark;
pub mod browser;
pub mod browser_fetch;
pub mod caldav;
pub mod carddav;
pub mod channel_agents;
pub mod code_check;
pub mod compaction;
pub mod code_edit;
pub mod code_smoke;
pub mod engine_adapter;
pub mod hardware_packs;
pub mod hip_check;
pub mod page_server;
pub mod model_server;
pub mod coding_agents;
pub mod code_checkpoints;
pub mod code_project;
pub mod code_runtime;
pub mod code_review;
pub mod terminal;
pub mod code_sandbox;
pub mod code_templates;
pub mod dav;
pub mod mail;
pub mod pro_code;
pub mod site_kit;
pub mod pro_plan;
pub mod whatsapp;
pub mod work_queue;

#[cfg(all(windows, feature = "computer-use"))]
pub mod capture;

#[cfg(all(not(windows), feature = "computer-use"))]
pub mod capture {
    use anyhow::{anyhow, Result};
    use std::path::PathBuf;

    pub fn capture_primary_to_png() -> Result<PathBuf> {
        Err(anyhow!(
            "Screen capture is currently only implemented on Windows."
        ))
    }
}

pub mod commands;
mod connections;
mod currency;
pub mod db;
pub mod first_run;
pub mod hardware;
pub mod image_gen;
pub mod picture_rules;
pub mod watermark;
mod web_search;
mod no_window;
pub mod inference;
pub mod llm_text;
#[cfg(feature = "computer-use")]
pub mod input;
pub mod models;
pub mod policy;
pub mod quiz_grade;
pub mod quiz_maths;
pub mod grades;
pub mod table_facts;
pub mod card_edit;
pub mod card_look;
pub mod app_howto;
pub mod app_lang;
pub mod deck_facts;
pub mod math_text;
pub mod routing;
pub mod sports;
pub mod routing_weights;
pub mod embed_router;
pub mod shortlist;
pub mod draft_depth;
pub mod cuda_check;
pub mod engine_backends;
pub mod folder_tidy;
pub mod mail_digest;
pub mod pc_facts;
pub mod secret_store;
pub mod mail_agent;
pub mod files_agent;
pub mod mail_actions;
pub mod subscriptions;
pub mod agent_intent;
pub mod card_reply;
mod table_card;
mod chat_table;
mod card_reply_weights;
pub mod new_email;
mod email_ready;
mod new_email_weights;
pub mod agent_intent_weights;
pub mod graph;
pub mod flow;
pub mod circuit;
pub mod school_catalog;
pub mod templates;
pub mod templates_ca;
pub mod text_safe;
pub mod oauth;
pub mod processes;
pub mod punnett;
pub mod econ;
pub mod table_totals;
pub mod tool_pages;
pub mod atom;
pub mod visual_intent;
pub mod concept_map;
pub mod data_chart;
pub mod timeline;
pub mod forces;
pub mod drawing_intent_weights;
pub mod embed_router_weights;
pub mod deck_intent_weights;
pub mod card_intent_weights;
pub mod kind_weights;
pub mod runtime;
pub mod study_intake;

#[cfg(all(windows, feature = "computer-use"))]
pub mod uia;

#[cfg(all(not(windows), feature = "computer-use"))]
pub mod uia {}

pub mod vision;

use tauri::Manager;

/// The tray menu's two items, kept so their words can follow the language.
struct TrayItems {
    open: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

/// The tray menu in the person's language. The interface sends its own words
/// once it has loaded them, so the tray needs no word list of its own; until
/// then (the first moments of a launch) it says "Open GreenCube" and "Quit".
#[tauri::command]
fn set_tray_words(items: tauri::State<'_, TrayItems>, open: String, quit: String) {
    let _ = items.open.set_text(open);
    let _ = items.quit.set_text(quit);
}

fn copy_dir_contents(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;

    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if entry.file_type()?.is_dir() {
            copy_dir_contents(&src_path, &dst_path)?;
        } else if !dst_path.exists() {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }

    Ok(())
}

/// The app's data folder (chats, settings, connected accounts), or GREENCUBE_DATA_DIR when set:
/// the test robot runs in a folder of its own, so it never reads the person's real inbox or
/// fills their chat list (29 Nov: Hector's own Gmail was connected on the test laptop).
pub fn data_dir_override(default: std::path::PathBuf) -> std::path::PathBuf {
    match std::env::var_os("GREENCUBE_DATA_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => {
            let dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&dir);
            dir
        }
        None => default,
    }
}

fn migrate_legacy_app_data_dir(new_data_dir: &Path) -> std::io::Result<bool> {
    if new_data_dir.join("conversations.db").exists() {
        return Ok(false);
    }

    let Some(parent) = new_data_dir.parent() else {
        return Ok(false);
    };

    let legacy_dir = parent.join("com.greencube.app");
    if legacy_dir == new_data_dir || !legacy_dir.exists() {
        return Ok(false);
    }

    copy_dir_contents(&legacy_dir, new_data_dir)?;
    Ok(true)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Any panic anywhere (worker threads included) gets logged with its
    // location before unwinding, so a failure is never a silent vanish —
    // the log always says what died and where. Part of the never-crash car:
    // what we can't prevent we must at least be able to diagnose.
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown location".to_string());
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_string());
        // The window library says this as the app closes, on every machine
        // (a friend's GTX 1650 log, Hector's laptop, 2026-09-13 to 09-26). The
        // app is already quitting and nothing is lost; logged as an ERROR it
        // sent every log reader chasing a crash that never happened.
        if location.contains("tao") && message.contains("cannot move state from Destroyed") {
            log::info!("Window closed (the window library's harmless shutdown message)");
            return;
        }
        // Redacted: a panic's message can quote the person's own text.
        log::error!(
            "PANIC at {location}: {}",
            commands::redact_panic_message(&message)
        );
    }));

    let builder = tauri::Builder::default();

    // Production must stay single-instance because closing to the tray keeps
    // the process alive. Dev builds deliberately skip this lock so `tauri dev`
    // cannot be intercepted by an older installed/tray instance.
    #[cfg(not(debug_assertions))]
    let builder = builder
        // MUST be the first plugin. Close-to-tray keeps the process alive, so
        // users who "closed" GreenCube launch the exe again — without this,
        // every launch was a WHOLE NEW instance: N tray cubes, N copies of a
        // multi-GB model fighting over RAM (the mystery memory pressure).
        // Now a second launch just surfaces the existing window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));

    // The app's own window never leaves the app: mid-answer it once showed greencube.app instead of the chat, with no
    // click, and every button was gone until a restart. Links people click open in their browser (App.tsx); anything
    // else that tries to move the window is refused and logged with where it wanted to go.
    let builder = builder.plugin(
        tauri::plugin::Builder::<tauri::Wry, ()>::new("stay-in-app")
            .on_navigation(|webview, url| {
                let allowed = main_window_may_open(webview.label(), url);
                if !allowed {
                    log::warn!("[window] the app's window tried to leave the app for {url}: refused");
                }
                allowed
            })
            .build(),
    );

    builder
        .setup(|app| {
            #[cfg(debug_assertions)]
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title("GreenCube (Dev)");
            }

            let _ = std::fs::create_dir_all(models::models_dir());
            // Web answers may read a bot-blocked page through a hidden, private
            // browser window; it needs the app to open one.
            browser_fetch::set_app_handle(app.handle().clone());
            browser_fetch::run_self_test_if_asked();

            // Log in release too (gated to Info) — release dev builds are how
            // we test on real hardware, and silent release builds left us
            // debugging the study pipeline blind.
            // The defaults kept ONE file of about 40 KB and deleted it each time it
            // filled — roughly an hour of chat. On 2026-09-17 a whole round of
            // testing was gone by the time it was read. 5 MB a file, the five
            // most recent kept: at most 25 MB, and days of history instead of an
            // hour, so a bug can still be traced the morning after it happened.
            app.handle().plugin(
                tauri_plugin_log::Builder::default()
                    .level(log::LevelFilter::Info)
                    .max_file_size(5_000_000)
                    .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(5))
                    // The time on the person's clock. UTC put every line two hours behind in Spain, so "it broke at
                    // 12:37" was hunted for at 12:37 and found at 10:37.
                    .timezone_strategy(tauri_plugin_log::TimezoneStrategy::UseLocal)
                    .build(),
            )?;
            // First thing in every log file: which version, which machine,
            // which engine, and how fast it measured. Friends send these by
            // hand when something breaks, and a log that does not say what it
            // ran on costs a round of questions before the first guess.
            commands::log_startup_report();
            // Cleanup is backgrounded so Docker cannot delay window startup.
            // The sandbox gate is marked before the thread starts, and every
            // new validation waits for the bounded container pass to finish.
            code_sandbox::start_stale_cleanup_background();
            commands::remember_app_for_router(app.handle().clone());
            let embedding_router = commands::embedding_router_wanted();
            if embedding_router && !embed_router::model_path().exists() {
                commands::fetch_embedding_router_in_background(app.handle().clone());
            } else {
                embed_router::start_loading(embedding_router);
            }

            // Auto-updater: installed apps pull signed updates from the R2 CDN
            // (models.greencube.app/updates/latest.json) so friends get fixes
            // without reinstalling. The frontend checks on launch; the process
            // plugin lets it relaunch into the new version after installing.
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            app.handle().plugin(tauri_plugin_process::init())?;
            // Native OS toast notifications (e.g. "GreenCube is updating…").
            app.handle().plugin(tauri_plugin_notification::init())?;
            // Native folder picker — used by the Code workspace to choose or
            // create a project folder on disk.
            app.handle().plugin(tauri_plugin_dialog::init())?;

            let data_dir = app.path().app_data_dir().map(crate::data_dir_override)?;
            match migrate_legacy_app_data_dir(&data_dir) {
                Ok(true) => {
                    log::info!(
                        "Migrated legacy app data from '{}' to '{}'",
                        data_dir
                            .parent()
                            .map(|parent| parent.join("com.greencube.app").display().to_string())
                            .unwrap_or_else(|| "unknown".to_string()),
                        data_dir.display()
                    );
                }
                Ok(false) => {}
                Err(e) => {
                    log::warn!(
                        "Failed to migrate legacy app data into '{}': {}",
                        commands::path_for_log(&data_dir),
                        e
                    );
                }
            }
            let db_path = data_dir.join("conversations.db");
            let db = db::Db::open(&db_path).map_err(|e| format!("Failed to open database: {e}"))?;
            // Paths go through path_for_log: the home folder is usually a name.
            log::info!("Database opened at {}", commands::path_for_log(&db_path));
            // A reply the app died writing last time goes back in its chat.
            match db.restore_reply_drafts() {
                Ok(0) => {}
                Ok(n) => log::info!("Kept {n} reply(ies) the app was writing when it closed"),
                Err(e) => log::warn!("Could not restore replies being written: {e}"),
            }
            commands::load_user_name(&db);
            commands::remember_address_from_notes(&db.address_notes().unwrap_or_default());
            // Left by the spelling repair, removed in 0.1.57: words from past replies, read by nothing now.
            for left_over in ["spelling-written-words.txt", "spelling_engines.txt"] {
                let _ = std::fs::remove_file(data_dir.join(left_over));
            }

            let hw = hardware::detect();
            log::info!(
                "Hardware: {} GB RAM ({} GB available), {} GB GPU VRAM, {} threads, battery={}, recommended={}",
                hw.total_ram_gb,
                hw.available_ram_gb,
                hw.gpu_vram_gb,
                hw.cpu_threads,
                hw.has_battery,
                hw.selected_model.display_name
            );
            log::info!(
                "Models directory: {}",
                models::models_dir().display()
            );
            log::info!(
                "Acceleration: {}",
                if crate::runtime::build_supports_metal() {
                    // Says what the BUILD supports; the actual per-load result
                    // ("Loaded model with Metal acceleration" / "retrying on
                    // CPU") is logged by runtime::load_model, because Metal can
                    // still decline a model the device cannot hold.
                    "Metal enabled"
                } else if crate::runtime::build_supports_vulkan() {
                    "Vulkan enabled"
                } else {
                    "CPU-only"
                }
            );

            let db = std::sync::Arc::new(std::sync::Mutex::new(db));
            commands::init_online_mode_from_settings(&db);
            // Load user-configured model folders BEFORE startup model discovery
            // so engines stored outside the default folder are found at launch.
            commands::load_model_folders(&db);

            let (fast, reasoning) = hardware::find_model_pair();

            let (model_path, model_name) = fast.unwrap_or_else(|| {
                log::warn!("No model files found in {}", commands::path_for_log(&models::models_dir()));
                (String::new(), String::from("No model available"))
            });
            let (reasoning_model_path, reasoning_model_name) =
                reasoning.unwrap_or_else(|| (String::new(), String::new()));

            let (coding_model_path, coding_model_name) =
                hardware::find_coding_model().unwrap_or_else(|| (String::new(), String::new()));

            log::info!("Fast model: {} ({})", model_name, commands::path_for_log(std::path::Path::new(&model_path)));
            if !reasoning_model_path.is_empty() {
                log::info!(
                    "Reasoning model: {} ({})",
                    reasoning_model_name,
                    reasoning_model_path
                );
            }
            if !coding_model_path.is_empty() {
                log::info!(
                    "Coding model: {} ({})",
                    coding_model_name,
                    coding_model_path
                );
            }

            let loaded = std::sync::Arc::new(std::sync::Mutex::new(None));

            // The UIA computer-use agent shares the resident chat model (see
            // agent_uia::run_session) instead of loading a separate one — no
            // second model to preload, no second copy in RAM.

            // Whether Code lets thinking engines think (off unless chosen).
            commands::init_code_thinking_from_settings(&db);
            commands::init_artifact_pace_from_settings(&db);
            commands::init_capabilities_from_settings(&db);
            commands::init_direct_mode_from_settings(&db);
            let dev_model_override = std::sync::Arc::new(std::sync::Mutex::new(None));
            // Restore the user's chosen model BEFORE the startup preload, so the
            // app warms up the model they picked rather than the automatic one.
            //
            // This comment was here already and described the intent correctly —
            // the two calls were simply in the wrong order, so it did the exact
            // opposite. A live log caught it: "Restored chosen model:
            // llama3.2-3b" immediately under "Preloading startup model: Gemma 4
            // E4B". Someone who picked the fast engine paid thirty seconds to
            // warm a 4.2 GB model they had chosen not to use, on a machine with
            // 5 GB free, and then waited again while it swapped.
            commands::init_selected_model_from_settings(&db, &dev_model_override);

            // Prefer the chosen engine's file; fall back to the automatic pick
            // when there is no choice stored, or when the chosen model is not
            // actually on disk (it can be deleted between runs).
            let (preload_path, preload_name) = dev_model_override
                .lock()
                .ok()
                .and_then(|guard| guard.clone())
                .and_then(|id| models::resolve_model_by_id(&id))
                .map(|(p, name)| (p.to_string_lossy().into_owned(), name))
                .unwrap_or_else(|| (model_path.clone(), model_name.clone()));

            // Benchmark the engine that is actually warm; capture the path before
            // the preload takes ownership of it.
            let bench_path = preload_path.clone();
            commands::preload_model_on_startup(loaded.clone(), preload_path, preload_name);
            commands::run_live_search_self_test_if_asked(loaded.clone());
            let stop_requested = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let agent_running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let agent_stop_requested =
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let memory_chat_gen = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let pending_detail_requests =
                std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
            let operator_permissions =
                std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashSet::new()));
            let obsidian_sync = std::sync::Arc::new(std::sync::Mutex::new(None));
            let channel_agents = channel_agents::ChannelAgentRuntime::default();
            let work_queue = work_queue::WorkCoordinator::new();
            let whatsapp = whatsapp::WhatsAppRuntime::default();
            let code_gen_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let code_gen_active = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

            // Run benchmark in background if stale. It times the engine the user
            // runs, not the automatic pick. The first message after launch budgets
            // its prompt from this number until a real message has been measured,
            // so timing Gemma while Llama answered gave Llama the wrong budget; and
            // loading a different model here put a second multi-GB engine in RAM
            // beside the preloaded one (live 2026-08-20: Gemma 4.2 GB timed while
            // Llama was loaded, on a machine with 5 GB free). Timing the same file
            // mostly shares its memory-mapped weights with the preload.
            if !bench_path.is_empty() {
                let bench_loaded = loaded.clone();
                std::thread::spawn(move || {
                    // Wait for model preload to finish
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    if !benchmark::should_benchmark() {
                        return;
                    }
                    // Then wait until the app is QUIET. Five seconds after
                    // launch is exactly when someone who just opened GreenCube
                    // is typing their first question, and this decodes 96
                    // tokens twice over on the same processor. The first answer
                    // must never be slow because we were busy measuring how
                    // fast answers are.
                    //
                    // Up to ten minutes of waiting, then leave it until the next
                    // launch. Someone using the app solidly for ten minutes is
                    // generating this measurement from their real messages
                    // anyway — see observed_decode in commands.rs, which
                    // prefers a rate seen in an actual reply over this one.
                    const QUIET_FOR_SECS: u64 = 20;
                    const GIVE_UP_AFTER: std::time::Duration = std::time::Duration::from_secs(600);
                    let waiting_since = std::time::Instant::now();
                    loop {
                        if waiting_since.elapsed() >= GIVE_UP_AFTER {
                            log::info!("Leaving the startup benchmark until next launch");
                            return;
                        }
                        if !benchmark::engine_is_idle(QUIET_FOR_SECS) {
                            std::thread::sleep(std::time::Duration::from_secs(5));
                            continue;
                        }
                        log::info!("Running startup benchmark...");
                        // The resident copy — the one that answers. A second
                        // copy found the card already full, ran on the
                        // processor, and filed the processor's speed as the
                        // machine's (docs/MEASUREMENTS.md, a friend's GTX 1650).
                        let result = benchmark::benchmark_engine(&bench_loaded, &bench_path, false);
                        match result.error.as_deref() {
                            // Someone asked something, or the engine is still
                            // loading: not a failure, nothing saved. Try again
                            // at the next quiet moment.
                            Some(benchmark::CANCELLED) => {
                                std::thread::sleep(std::time::Duration::from_secs(5));
                                continue;
                            }
                            // A different engine is in memory now (they switched,
                            // or it was let go to make room). Wait for ours.
                            Some(benchmark::NOT_RESIDENT) => {
                                std::thread::sleep(std::time::Duration::from_secs(30));
                                continue;
                            }
                            _ => return,
                        }
                    }
                });
            }

            let app_state = commands::AppState {
                model_name,
                model_path,
                reasoning_model_name,
                reasoning_model_path,
                coding_model_name,
                coding_model_path,
                loaded,
                db,
                dev_model_override,
                stop_requested,
                agent_running,
                agent_stop_requested,
                memory_chat_gen,
                pending_detail_requests,
                operator_permissions,
                obsidian_sync,
                generating_conversation: std::sync::Arc::new(std::sync::Mutex::new(None)),
                channel_agents,
                work_queue,
                whatsapp,
                code_gen_stop,
                code_gen_active,
            };

            commands::resume_obsidian_sync_if_configured(
                app.handle().clone(),
                app_state.db.clone(),
                app_state.loaded.clone(),
                app_state.model_path.clone(),
                app_state.obsidian_sync.clone(),
            );

            app.manage(app_state);
            // Coding agents find GreenCube's model where they left it.
            model_server::start_if_remembered(app.handle());
            channel_agents::resume_saved_agents(app.handle().clone());
            whatsapp::resume_on_startup(app.handle().clone());

            // Warm-start layer 2: system tray persistence. Build the tray
            // icon + menu, then intercept the main window's CloseRequested
            // event so closing hides instead of exits. The process — and
            // every preloaded model + KV cache — survives across opens.
            let open_item =
                MenuItem::with_id(app, "tray_open", "Open GreenCube", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "tray_quit", "Quit", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&open_item, &quit_item])?;
            app.manage(TrayItems { open: open_item.clone(), quit: quit_item.clone() });

            let _tray = TrayIconBuilder::new()
                .icon(
                    app.default_window_icon()
                        .cloned()
                        .ok_or_else(|| {
                            tauri::Error::AssetNotFound(
                                "default window icon for tray".to_string(),
                            )
                        })?,
                )
                .icon_as_template(cfg!(target_os = "macos"))
                .menu(&tray_menu)
                .tooltip("GreenCube")
                .on_menu_event(|app: &tauri::AppHandle<tauri::Wry>, event| match event.id.as_ref() {
                    "tray_open" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "tray_quit" => {
                        code_runtime::stop_active_task_for_shutdown();
                        if code_sandbox::begin_shutdown_cleanup() {
                            let exit_app = app.clone();
                            let spawn = std::thread::Builder::new()
                                .name("greencube-shutdown-cleanup".to_string())
                                .spawn(move || {
                                    if let Err(error) = code_sandbox::cleanup_for_shutdown() {
                                        if code_sandbox::docker_not_in_use(&error) {
                                            log::debug!("No isolated containers to clean at shutdown: {error}");
                                        } else {
                                            log::warn!(
                                                "Could not finish isolated-container shutdown cleanup: {error}"
                                            );
                                        }
                                    }
                                    exit_app.exit(0);
                                });
                            if let Err(error) = spawn {
                                log::warn!(
                                    "Could not start isolated-container shutdown cleanup: {error}"
                                );
                                app.exit(0);
                            }
                        }
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray: &tauri::tray::TrayIcon<tauri::Wry>, event| {
                    // Left-click on the tray icon → open / focus the window
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;

            // Hide on close instead of exiting. Right-click tray → Quit is
            // the only path that actually exits the process.
            if let Some(main_window) = app.get_webview_window("main") {
                let win = main_window.clone();
                main_window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        let _ = win.hide();
                        api.prevent_close();
                    }
                });
            }

            // Warm-start layer 4: when launched at system sign-in (the
            // autostart entry passes --autostart), start hidden in the tray.
            // The user didn't ask for a window — they get a warm engine that
            // preloaded its model in the background, ready the instant they
            // open it from the tray.
            if std::env::args().any(|arg| arg == "--autostart") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                    log::info!("Launched via autostart — starting hidden in the tray");
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            set_tray_words,
            email_ready::more_than_one_email,
            commands::take_low_memory_warning,
            commands::log_ui_crash,
            commands::get_model_info,
            commands::get_hardware_profile,
            commands::is_first_run,
            commands::send_message_streaming,
            commands::list_conversations,
            commands::search_conversations,
            commands::load_conversation,
            commands::remove_messages_from_user_turn,
            commands::get_conversation_summary,
            commands::get_conversation_context_status,
            commands::compact_conversation,
            commands::get_conversation_preview,
            commands::get_conversation_folder,
            commands::update_conversation_folder,
            commands::delete_conversation,
            commands::delete_all_conversations,
            commands::rescan_conversations_for_memories,
            commands::get_obsidian_sync_status,
            commands::connect_obsidian_vault,
            commands::resync_obsidian_vault,
            commands::create_memory_folder,
            commands::delete_memory_folder,
            commands::disconnect_obsidian_vault,
            commands::list_models,
            commands::download_model,
            commands::list_artifacts,
            commands::list_conversation_artifacts,
            commands::get_artifact,
            commands::delete_artifact,
            commands::rename_artifact,
            commands::get_local_query_count,
            commands::list_memories,
            commands::list_memory_folders,
            commands::list_obsidian_notes,
            commands::add_memory,
            commands::update_memory,
            commands::delete_memory,
            commands::clear_memories,
            commands::read_file_for_memory,
            commands::extract_pdf_bytes,
            commands::extract_pdf,
            commands::extract_docx,
            commands::unpack_zip,
            commands::extract_pptx,
            commands::extract_xlsx,
            commands::build_study_digest,
            commands::set_active_model,
            commands::get_model_folders,
            commands::get_code_thinking,
            commands::set_code_thinking,
            commands::add_model_folder,
            commands::remove_model_folder,
            commands::rescan_models,
            commands::get_active_model,
            commands::image_reading_available,
            commands::get_direct_mode_settings,
            commands::set_direct_mode_settings,
            commands::get_cloud_api_settings,
            commands::set_cloud_api_settings,
            commands::test_cloud_api_connection,
            commands::stop_generation,
            commands::live_reply,
            commands::generating_conversation_id,
            commands::describe_image,
            commands::describe_images,
            commands::get_user_display_name,
            commands::set_user_display_name,
            commands::delete_model,
            commands::replace_model,
            commands::computer_use_uia_available,
            commands::computer_use_uia_model_name,
            commands::start_computer_use_uia,
            commands::stop_computer_use_uia,
            commands::classify_intent,
            commands::classify_study_intent,
            commands::get_online_mode,
            commands::set_online_mode,
            commands::get_artifact_pace,
            commands::set_artifact_pace,
            commands::webpage_needs_confirmation,
            commands::deck_needs_choice,
            commands::tidy_request,
            card_reply::card_reply,
            commands::mail_request,
            commands::mail_google_available,
            commands::mail_action_plan,
            commands::mail_action_apply,
            commands::mail_action_undo,
            commands::mail_connect,
            commands::mail_disconnect,
            commands::mail_send,
            connector_pc::whatsapp_send,
            commands::save_card_note,
            commands::save_chat_card,
            commands::update_chat_card,
            commands::list_chat_cards,
            commands::mail_accounts,
            commands::mail_adds_inbox,
            commands::bookings_connect,
            commands::bookings_disconnect,
            commands::bookings_connected,
            commands::mcp_servers,
            commands::mcp_save,
            commands::pc_apps_found,
            commands::google_drive_ready,
            commands::google_drive_save,
            commands::tidy_plan,
            commands::tidy_apply,
            commands::tidy_undo,
            commands::undo_artifact,
            commands::save_sent_image,
            commands::sent_images,
            commands::kept_attachments,
            commands::get_capabilities,
            commands::set_capability,
            commands::save_export_file,
            commands::reveal_export_file,
            image_gen::image_status,
            image_gen::download_image_models,
            image_gen::generate_image,
            image_gen::save_start_picture,
            image_gen::cancel_image,
            image_gen::list_images,
            image_gen::read_image,
            image_gen::delete_image,
            commands::open_logs_folder,
            commands::save_logs_bundle,
            commands::online_feature_ready,
            commands::get_account_gate,
            commands::cache_account_entitlement,
            commands::clear_account_entitlement,
            commands::oauth_loopback_start,
            commands::oauth_loopback_wait,
            commands::set_autostart,
            commands::get_autostart,
            commands::list_operator_permissions,
            commands::set_operator_permission,
            commands::get_google_workspace_status,
            commands::get_microsoft_365_status,
            commands::get_github_status,
            commands::get_notion_status,
            commands::get_dropbox_status,
            commands::get_slack_status,
            commands::get_apple_icloud_status,
            commands::connect_apple_icloud_account,
            commands::disconnect_apple_icloud_account,
            commands::list_apple_calendar_events,
            commands::list_apple_reminders,
            commands::list_apple_contacts,
            commands::list_apple_mail_messages,
            commands::list_app_integrations,
            commands::set_app_integration_owner_setup,
            commands::clear_app_integration_owner_setup,
            commands::set_google_workspace_config,
            commands::disconnect_google_workspace,
            commands::disconnect_microsoft_365,
            commands::disconnect_github,
            commands::disconnect_notion,
            commands::disconnect_dropbox,
            commands::connect_slack_workspace,
            commands::disconnect_slack,
            commands::begin_google_workspace_oauth_connect,
            commands::begin_microsoft_365_oauth_connect,
            commands::begin_notion_oauth_connect,
            commands::begin_dropbox_oauth_connect,
            commands::begin_github_device_connect,
            commands::get_google_workspace_oauth_status,
            commands::get_microsoft_365_oauth_status,
            commands::get_notion_oauth_status,
            commands::get_dropbox_oauth_status,
            commands::get_github_device_flow_status,
            commands::clear_google_workspace_oauth_status,
            commands::clear_microsoft_365_oauth_status,
            commands::clear_notion_oauth_status,
            commands::clear_dropbox_oauth_status,
            commands::clear_github_device_flow_status,
            commands::open_external_url,
            commands::confirm_agent_action,
            commands::cancel_agent_action,
            commands::list_github_repositories,
            commands::search_notion_pages,
            commands::list_dropbox_files,
            commands::list_google_calendar_events,
            commands::list_microsoft_365_calendar_events,
            commands::list_slack_conversations,
            commands::open_operator_surface,
            commands::list_operator_directory,
            commands::read_operator_text_file,
            commands::fetch_operator_browser_page,
            commands::search_operator_web,
            commands::search_code_reference_web,
            commands::run_live_search_eval,
            commands::run_benchmark,
            commands::run_tune_up,
            commands::preload_chosen_engine,
            first_run::engine_warm_state,
            first_run::engine_disk_free,
            first_run::open_memory_monitor,
            commands::tune_up_plan,
            commands::welcome_was_seen,
            commands::mark_welcome_seen,
            commands::get_machine_report,
            commands::get_benchmark_results,
            channel_agents::test_telegram_agent,
            channel_agents::start_telegram_agent,
            channel_agents::stop_channel_agent,
            channel_agents::delete_channel_agent,
            channel_agents::get_channel_agent_statuses,
            channel_agents::get_coding_agent_sessions,
            channel_agents::get_coding_agent_sandbox_status,
            channel_agents::prepare_coding_agent_sandbox,
            channel_agents::list_coding_agent_checkpoints,
            channel_agents::get_coding_agent_checkpoint_diff,
            channel_agents::restore_coding_agent_checkpoint,
            channel_agents::ensure_local_coding_agent,
            channel_agents::open_coding_project,
            channel_agents::plan_coding_project_open,
            channel_agents::open_local_preview,
            channel_agents::start_coding_agent_task,
            channel_agents::stop_coding_agent_task,
            work_queue::get_work_queue_status,
            work_queue::enqueue_work_item,
            work_queue::cancel_work_item,
            work_queue::keep_work_item_alive,
            automation_delivery::check_automation_readiness,
            automation_delivery::deliver_automation_output,
            whatsapp::get_whatsapp_status,
            whatsapp::connect_whatsapp,
            whatsapp::disconnect_whatsapp,
            whatsapp::get_whatsapp_agent_statuses,
            whatsapp::start_whatsapp_agent,
            whatsapp::stop_whatsapp_agent,
            whatsapp::delete_whatsapp_agent,
            commands::get_whatsapp_business_status,
            commands::save_whatsapp_business_config,
            commands::disconnect_whatsapp_business,
            commands::send_whatsapp_business_test_message,
            pro_code::list_code_templates,
            pro_code::get_code_generation_status,
            pro_code::generate_code,
            pro_code::stop_code_generation,
            code_project::list_code_project_files,
            code_project::read_code_project_file,
            code_project::write_code_project_file,
            code_project::add_file_to_code_project,
            code_project::create_code_project_file,
            code_project::rename_code_project_file,
            code_project::delete_code_project_file,
            code_runtime::inspect_code_project_tasks,
            code_runtime::run_code_project_task,
            code_runtime::get_code_project_task_status,
            code_runtime::stop_code_project_task,
            model_server::model_server_start,
            model_server::model_server_stop,
            model_server::model_server_status,
            coding_agents::coding_agents_list,
            coding_agents::coding_agent_setup,
            coding_agents::coding_model_choose,
            terminal::terminal_start,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_close,
            code_review::get_pending_review,
            code_review::apply_pending_review,
            code_review::discard_pending_review,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_app, event| {
            // A shell opened in the Developer terminal never outlives the app.
            if let tauri::RunEvent::Exit = event {
                terminal::close_all();
                cuda_check::app_closing();
                hip_check::app_closing();
            }
        });
}

/// Where a window may go. Only the app's own window is held: its pages are served from
/// tauri.localhost (localhost:1420 while developing). Reader windows and others go anywhere.
fn main_window_may_open(label: &str, url: &tauri::Url) -> bool {
    if label != "main" {
        return true;
    }
    match url.scheme() {
        "tauri" | "about" => true,
        "http" | "https" => match url.host_str() {
            Some("tauri.localhost") => true,
            Some("localhost") | Some("127.0.0.1") => cfg!(debug_assertions) && url.port() == Some(1420),
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod window_tests {
    use super::main_window_may_open;

    #[test]
    fn the_apps_window_stays_in_the_app() {
        let url = |s: &str| tauri::Url::parse(s).unwrap();
        assert!(main_window_may_open("main", &url("http://tauri.localhost/")));
        assert!(main_window_may_open("main", &url("http://tauri.localhost/index.html#chat")));
        assert!(main_window_may_open("main", &url("tauri://localhost/")));
        assert!(!main_window_may_open("main", &url("https://greencube.app/")));
        assert!(!main_window_may_open("main", &url("https://evil.example/tauri.localhost")));
        assert!(!main_window_may_open("main", &url("file:///C:/Users/x/page.html")));
        assert!(!main_window_may_open("main", &url("data:text/html,hi")));
        assert!(main_window_may_open("gc-read-123", &url("https://www.payscale.com/")), "a reader window reads anything");
    }
}
