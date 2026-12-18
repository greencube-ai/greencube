//! Small questions the first-run screens ask the backend.

use crate::commands::AppState;
use std::sync::TryLockError;
use tauri::State;

/// Where the engine warm-up after setup has got to, for "Getting it ready".
///
/// `preload_chosen_engine` loads the engine and reads its fixed instructions on
/// a thread, holding the engine's lock the whole time, and says nothing when it
/// finishes. So: lock held = still warming; engine in memory = ready; neither =
/// nothing is loading (the preload decided to leave it for the first message,
/// e.g. memory too tight), which the screen treats as ready too.
#[tauri::command]
pub fn engine_warm_state(state: State<'_, AppState>) -> &'static str {
    match state.loaded.try_lock() {
        Err(TryLockError::WouldBlock) => "warming",
        Ok(guard) if guard.is_some() => "ready",
        _ => "idle",
    }
}

/// Free space, in bytes, on the drive the engines are saved to, so setup can
/// say "not enough room" before a download instead of failing halfway. None
/// when the drive can't be found (setup then just tries).
#[tauri::command]
pub fn engine_disk_free() -> Option<u64> {
    let dir = crate::models::models_dir();
    let dir = dir.to_string_lossy().to_lowercase();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .iter()
        .filter(|disk| dir.starts_with(&disk.mount_point().to_string_lossy().to_lowercase()))
        // The deepest mount that holds the folder (a drive mounted in a folder wins over C:\).
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| disk.available_space())
}

/// "Show me what's using memory": opens the system's own memory view, so
/// someone told their PC is short on free memory can see which apps hold it.
/// Task Manager on Windows, Activity Monitor on a Mac. Nothing is read or
/// closed by GreenCube; the person decides what to close.
#[tauri::command]
pub fn open_memory_monitor() -> Result<(), String> {
    // Through the shell ("start"), not spawned directly: Task Manager asks for
    // the highest rights the account has, and a direct spawn from a normal app
    // fails on admin accounts with "requires elevation" (os error 740).
    #[cfg(target_os = "windows")]
    let result = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", "taskmgr.exe"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").args(["-a", "Activity Monitor"]).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let result: std::io::Result<std::process::Child> =
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no memory monitor on this system"));
    result.map(|_| ()).map_err(|e| e.to_string())
}
