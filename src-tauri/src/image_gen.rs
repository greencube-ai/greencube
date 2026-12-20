//! Making pictures: Z-Image Turbo through stable-diffusion.cpp.
//!
//! The engine runs as a SEPARATE PROCESS (`sd-cli.exe`), never inside
//! GreenCube. A failed allocation inside ggml aborts whatever process it is in,
//! uncatchably — inside GreenCube that would close the app and lose the chat;
//! inside a helper it loses one picture and the app says so. Same reasoning as
//! the image-reading helper (`run_vision_sidecar_batch`).
//!
//! Measured on the laptop, 2026-09-23 (docs/MEASUREMENTS.md): 512×512 at 8
//! steps took 11 m 27 s on the processor and 2 m 38 s on the Intel graphics,
//! with 6.3-6.8 GB in use at the peak. So:
//!   * one engine build (Vulkan) serves everyone — it carries the CPU backends
//!     and falls back to integrated graphics or the processor by itself;
//!   * a machine that cannot FIT it is told so before anything starts (the
//!     memory check below) — a crash is not an acceptable way to learn that;
//!   * a slow machine is told how long it will take, and chooses.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::AppState;

/// The three files Z-Image Turbo needs, as they are named on the CDN.
pub const IMAGE_FILES: [(&str, u64); 3] = [
    ("z_image_turbo-Q4_K.gguf", 3_864_250_304),
    ("z_image_turbo-llm-Qwen3-4B-Instruct-2507-Q4_K_M.gguf", 2_497_281_120),
    ("z_image_turbo-vae-ae.safetensors", 335_304_388),
];

/// The id download events carry, so the Images tab can tell its progress from
/// a chat engine's.
pub const IMAGE_DOWNLOAD_ID: &str = "image-engine";

/// Room a picture needs before it starts, as Windows counts it: COMMIT, the
/// memory it can promise (RAM plus page file), not what happens to be free.
///
/// Measured 2026-09-27 on the 16 GB laptop, three pictures: the engine's peak
/// commit was 7,055-7,057 MB every time. They all came out, at the usual speed
/// (122-128 s), with only 5.7 GB and even 3.8 GB of memory "available" —
/// Windows moves idle pages aside. The check used to demand 7.5 GB AVAILABLE,
/// which that laptop almost never has with a browser open, so it refused
/// pictures that would have worked ("it keeps saying I need more memory").
/// 7.5 GB of commit is the measured peak plus room for Windows.
///
/// And even that is only "comfortable", not "required": the same afternoon a
/// picture came out with Windows able to promise just 5.7 GB and 2.5 GB of RAM
/// free — Windows grew its page file on the spot (163 s instead of ~125). So
/// below this the picture still goes, with a note that it may be slower; it is
/// refused only when the page file has no disk left to grow into either
/// (Hector: "it still asks for 2 GB more — lower the limit").
pub const IMAGE_MEMORY_NEEDED: u64 = 7_500 * 1024 * 1024;

/// Disk the page file must keep free for everything else on the drive.
const DISK_KEPT_FREE: u64 = 2 * 1024 * 1024 * 1024;

/// Installed memory below which pictures are never offered: the model needs
/// ~7.3 GB free at once, which an 8 GB machine never has with Windows running.
/// 16 GB measured fine once the chat engine is released; 12 is the floor.
pub const IMAGE_MIN_TOTAL_MEMORY: u64 = 12 * 1024 * 1024 * 1024;

/// Steps and guidance Z-Image Turbo is made for.
const STEPS: u32 = 8;
/// How far a picture made from another may move away from it: 0 keeps it,
/// 1 ignores it. Measured on real pictures (see docs/MEASUREMENTS.md).
const START_STRENGTH: f32 = 0.9;

/// One picture at a time: two would need twice the memory.
static GENERATING: AtomicBool = AtomicBool::new(false);
/// Set to stop the picture being made.
static CANCEL: AtomicBool = AtomicBool::new(false);

fn models_dir() -> PathBuf {
    crate::models::models_dir()
}

/// Whether every model file is present at its full size.
pub fn models_installed() -> bool {
    IMAGE_FILES.iter().all(|(name, size)| {
        std::fs::metadata(models_dir().join(name))
            .map(|m| m.len() == *size)
            .unwrap_or(false)
    })
}

fn missing_bytes() -> u64 {
    IMAGE_FILES
        .iter()
        .filter(|(name, size)| {
            std::fs::metadata(models_dir().join(name))
                .map(|m| m.len() != *size)
                .unwrap_or(true)
        })
        .map(|(_, size)| *size)
        .sum()
}

/// Pinned stable-diffusion.cpp Windows Vulkan release (carries all CPU backends too).
/// Downloaded on-demand the first time the user clicks Download in the Images tab,
/// keeping the Windows installer ~20 MB smaller (-90.4 MB unpacked).
#[cfg(windows)]
const SD_ENGINE_RELEASE: &str = "master-899-28b454b";
#[cfg(windows)]
const SD_ENGINE_URL: &str =
    "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-899-28b454b/sd-master-28b454b-bin-win-vulkan-x64.zip";
#[cfg(windows)]
const SD_ENGINE_SHA256: &str =
    "3a4e5a75f022e4c0cad3e5a28c5921683adcb1808c0dd8e8a3536493497c793b";
#[cfg(windows)]
const SD_ENGINE_ESTIMATED_BYTES: u64 = 25 * 1024 * 1024;
#[cfg(windows)]
const SD_ENGINE_FILES: &[&str] = &[
    "sd-cli.exe",
    "stable-diffusion.dll",
    "ggml.dll",
    "ggml-base.dll",
    "ggml-vulkan.dll",
    "ggml-cpu-alderlake.dll",
    "ggml-cpu-cannonlake.dll",
    "ggml-cpu-cascadelake.dll",
    "ggml-cpu-haswell.dll",
    "ggml-cpu-icelake.dll",
    "ggml-cpu-sandybridge.dll",
    "ggml-cpu-skylakex.dll",
    "ggml-cpu-sse42.dll",
    "ggml-cpu-x64.dll",
    "libsharpyuv.dll",
    "libwebp.dll",
    "libwebpmux.dll",
    "webm.dll",
    "stable-diffusion.cpp.txt",
    "ggml.txt",
];

fn downloaded_engine_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|dir| dir.join("sd-engine"))
}

/// Where `sd-cli.exe` lives: downloaded on-demand in GreenCube's local data
/// folder, bundled with older installers, or — for development — `src-tauri/sd-engine`.
fn engine_path(app: &AppHandle) -> Option<PathBuf> {
    let name = if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" };
    let downloaded = downloaded_engine_dir(app).map(|dir| dir.join(name));
    let bundled = app
        .path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join("sd-engine").join(name));
    let dev = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sd-engine").join(name));
    [downloaded, bundled, dev].into_iter().flatten().find(|path| path.is_file())
}

#[cfg(windows)]
fn extract_sd_engine_zip(zip_path: &Path, target_dir: &Path) -> Result<(), String> {
    let parent = target_dir.parent().ok_or_else(|| "Could not locate sd-engine parent folder.".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}"))?;
    let staging = parent.join("sd-engine.part");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("Could not create staging folder: {e}"))?;

    let file = std::fs::File::open(zip_path).map_err(|e| format!("Could not open engine archive: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Engine archive is damaged: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Could not read archive entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(name) = entry.enclosed_name().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())) else {
            continue;
        };
        if !SD_ENGINE_FILES.iter().any(|keep| keep.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let mut out = std::fs::File::create(staging.join(&name))
            .map_err(|e| format!("Could not write {name}: {e}"))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("Could not unpack {name}: {e}"))?;
    }
    drop(archive);

    if !staging.join("sd-cli.exe").is_file() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("The downloaded picture engine was missing sd-cli.exe.".to_string());
    }
    let _ = std::fs::write(staging.join("RELEASE.txt"), format!("{SD_ENGINE_RELEASE}\n"));
    let _ = std::fs::remove_dir_all(target_dir);
    std::fs::rename(&staging, target_dir).map_err(|e| {
        let _ = std::fs::remove_dir_all(&staging);
        format!("Could not finish installing the picture engine: {e}")
    })?;
    Ok(())
}

#[cfg(windows)]
fn ensure_sd_engine_downloaded(app: &AppHandle) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;

    if engine_path(app).is_some() {
        return Ok(());
    }
    let target_dir = downloaded_engine_dir(app)
        .ok_or_else(|| "Could not find GreenCube's local data folder.".to_string())?;
    let parent = target_dir
        .parent()
        .ok_or_else(|| "Could not find GreenCube's local data folder.".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}"))?;
    let zip_path = parent.join("sd-engine.zip.part");
    let _ = std::fs::remove_file(&zip_path);

    log::info!("Pictures: downloading picture engine ({SD_ENGINE_RELEASE}) on demand");
    let mut response = reqwest::blocking::Client::builder()
        .timeout(None::<Duration>)
        .build()
        .map_err(|e| format!("Could not start download: {e}"))?
        .get(SD_ENGINE_URL)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Could not download the picture engine: {e}"))?;

    let mut file = std::fs::File::create(&zip_path).map_err(|e| format!("Could not save archive: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = response.read(&mut buf).map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("Disk write failed: {e}"))?;
    }
    drop(file);

    let digest = format!("{:x}", hasher.finalize());
    if !digest.eq_ignore_ascii_case(SD_ENGINE_SHA256) {
        let _ = std::fs::remove_file(&zip_path);
        return Err("Picture engine checksum mismatch; download rejected for safety.".to_string());
    }

    let result = extract_sd_engine_zip(&zip_path, &target_dir);
    let _ = std::fs::remove_file(&zip_path);
    result
}

#[cfg(not(windows))]
fn ensure_sd_engine_downloaded(app: &AppHandle) -> Result<(), String> {
    if engine_path(app).is_some() {
        Ok(())
    } else {
        Err("The picture engine is not available on this platform yet.".to_string())
    }
}

/// Where pictures are kept: GreenCube's own folder on this computer, which no
/// cloud sync reaches. They used to go to Pictures\GreenCube, and where OneDrive
/// backs up Pictures — a common Windows default — every picture was uploaded to
/// Microsoft's cloud, against "nothing leaves your computer"; five of Hector's
/// went missing there without the app deleting them (2026-10-07). The Library
/// and "Show in folder" are how people reach them.
fn pictures_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("Could not find GreenCube's data folder: {e}"))?
        .join("Pictures");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    static MOVED: std::sync::Once = std::sync::Once::new();
    MOVED.call_once(|| bring_old_pictures_home(app, &dir));
    Ok(dir)
}

/// Pictures made before this sit in Pictures\GreenCube: moved, once, into the
/// local folder, so the Library still shows them and they leave the cloud.
fn bring_old_pictures_home(app: &AppHandle, dir: &Path) {
    let Some(old) = app
        .path()
        .picture_dir()
        .or_else(|_| app.path().home_dir().map(|home| home.join("Pictures")))
        .ok()
        .map(|base| base.join("GreenCube"))
    else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&old) else { return };
    let mut moved = 0;
    for entry in entries.flatten() {
        let from = entry.path();
        let kind = from.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(kind, "png" | "json") {
            continue;
        }
        let Some(name) = from.file_name() else { continue };
        let to = dir.join(name);
        if to.exists() {
            continue;
        }
        let done = std::fs::rename(&from, &to).is_ok()
            || (std::fs::copy(&from, &to).is_ok() && std::fs::remove_file(&from).is_ok());
        moved += done as usize;
    }
    let _ = std::fs::remove_dir(&old); // only if now empty
    if moved > 0 {
        log::info!("Pictures: moved {moved} file(s) from Pictures\\GreenCube to GreenCube's own folder");
    }
}

/// Where a picture to start from waits, already at the size it will be drawn
/// at. Only the newest is kept.
fn start_pictures_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir().map(crate::data_dir_override)
        .map_err(|e| format!("Could not find GreenCube's data folder: {e}"))?
        .join("picture-starts");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Keeps a picture (PNG, already sized by the app) to make the next one from.
/// Returns where it was kept, for `generate_image`'s `start_from`.
#[tauri::command]
pub fn save_start_picture(bytes: Vec<u8>, app: AppHandle) -> Result<String, String> {
    if !bytes.starts_with(b"\x89PNG") {
        return Err("That picture could not be read.".to_string());
    }
    let dir = start_pictures_dir(&app)?;
    if let Ok(old) = std::fs::read_dir(&dir) {
        for entry in old.flatten() {
            std::fs::remove_file(entry.path()).ok();
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("start-{stamp}.png"));
    std::fs::write(&path, bytes).map_err(|e| format!("Could not keep the picture: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

fn total_memory() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory()
}

/// Whether this computer has the memory pictures need at all. Below it the
/// chat never offers Images: the offer led straight to "not enough memory".
pub fn machine_can_make_pictures() -> bool {
    total_memory() >= IMAGE_MIN_TOTAL_MEMORY
}

/// What the chat says to a request for a picture, with "Make it in Images" right
/// under it. The first picture fetches the picture engine, so that is said too.
/// In the language of the message, and naming the button by where it is, not by
/// its label: the label follows the app's language, the reply the message's, and
/// "Pulsa Hazla en Imágenes" sat over an English "Make it in Images" (hand
/// review, 11-10). French, Catalan and Portuguese got the Spanish line.
pub fn picture_is_made_in_images_note(message: &str) -> String {
    use crate::app_lang::Lang;
    let (note, first_time) = match crate::app_lang::of(message) {
        Lang::Es => ("Las imágenes se crean en la pestaña Imágenes. Pulsa el botón de aquí abajo y tu descripción estará lista allí.", " La primera vez descarga unos 7 GB."),
        Lang::Ca => ("Les imatges es fan a la pestanya d'imatges. Prem el botó d'aquí sota i la teva descripció t'hi estarà esperant.", " La primera vegada es descarreguen uns 7 GB."),
        Lang::Fr => ("Les images se font dans l'onglet Images. Appuie sur le bouton juste en dessous et ta description t'y attendra.", " La première fois, environ 7 Go sont téléchargés."),
        Lang::Pt => ("As imagens são feitas no separador Imagens. Carrega no botão logo abaixo e a tua descrição vai estar lá à tua espera.", " Da primeira vez descarrega cerca de 7 GB."),
        Lang::It => ("Le immagini si creano nella scheda Immagini. Premi il pulsante qui sotto e la tua descrizione ti aspetterà lì.", " La prima volta scarica circa 7 GB."),
        Lang::De => ("Bilder entstehen im Tab Bilder. Drück den Knopf direkt darunter, dann wartet deine Beschreibung dort.", " Beim ersten Mal werden etwa 7 GB geladen."),
        Lang::Nl => ("Afbeeldingen maak je op het tabblad Afbeeldingen. Druk op de knop hieronder en je beschrijving staat daar klaar.", " De eerste keer wordt ongeveer 7 GB gedownload."),
        Lang::En => ("Pictures are made in the Images tab. Press the button just below and your description will be waiting there.", " The first time downloads about 7 GB."),
    };
    if models_installed() {
        note.to_string()
    } else {
        format!("{note}{first_time}")
    }
}

/// What the chat says instead of offering Images on a computer too small for
/// pictures, in the person's language.
pub fn too_small_for_pictures_note(spanish: bool) -> String {
    let have = (total_memory() as f64 / 1_073_741_824.0).round();
    let need = IMAGE_MIN_TOTAL_MEMORY / 1_073_741_824;
    if spanish {
        format!(
            "\n\n*Para crear imágenes, GreenCube necesita un ordenador con al menos {need} GB de \
             memoria; este tiene {have:.0} GB.*"
        )
    } else {
        format!(
            "\n\n*Making pictures needs a computer with at least {need} GB of memory; this one \
             has {have:.0} GB.*"
        )
    }
}

/// How much Windows can still promise a new process (commit headroom). Other
/// systems have no such number; there, available memory stands in.
#[cfg(windows)]
fn free_memory() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => status.ullAvailPageFile,
        Err(_) => available_memory(),
    }
}

#[cfg(not(windows))]
fn free_memory() -> u64 {
    available_memory()
}

/// What a picture can have: what Windows can promise now, plus what its page
/// file can still grow into on the system drive (keeping some disk free).
/// Only Windows has a growable page file; elsewhere this is plain free memory.
fn room_for_picture() -> u64 {
    let now = free_memory();
    if !cfg!(windows) {
        return now;
    }
    let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let disk_free = disks
        .iter()
        .find(|disk| {
            disk.mount_point()
                .to_string_lossy()
                .to_uppercase()
                .starts_with(&system_drive.to_uppercase())
        })
        .map(|disk| disk.available_space())
        .unwrap_or(0);
    now.saturating_add(disk_free.saturating_sub(DISK_KEPT_FREE))
}

fn available_memory() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    crate::hardware::available_memory_bytes(&sys)
}

/// Seconds a 512×512 picture is expected to take here: the last one this
/// machine actually made, or the measurement for its kind of machine.
fn estimated_seconds(app: &AppHandle) -> u64 {
    if let Some(seconds) = last_measured_seconds(app) {
        return seconds;
    }
    if crate::hardware::gpu_adapter_present() {
        160 // integrated graphics, measured 2 m 38 s
    } else {
        690 // processor only, measured 11 m 27 s
    }
}

fn timing_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().map(crate::data_dir_override).ok().map(|dir| dir.join("image-timing.txt"))
}

fn last_measured_seconds(app: &AppHandle) -> Option<u64> {
    let text = std::fs::read_to_string(timing_file(app)?).ok()?;
    text.trim().parse().ok().filter(|s: &u64| *s > 0)
}

fn remember_seconds(app: &AppHandle, seconds: u64) {
    if let Some(path) = timing_file(app) {
        let _ = std::fs::write(path, seconds.to_string());
    }
}

#[derive(Serialize)]
pub struct ImageStatus {
    /// The picture engine is bundled (or, in development, fetched).
    engine_ready: bool,
    /// All three model files are downloaded.
    models_ready: bool,
    /// Bytes still to download before pictures can be made.
    missing_bytes: u64,
    /// Whether this computer has enough memory installed to EVER make one.
    /// False means the tab explains why and offers no download.
    machine_can_fit: bool,
    total_gb: f64,
    /// The installed memory pictures need, for that explanation.
    min_total_gb: f64,
    /// Whether a picture can be made right now at all: what Windows can promise,
    /// plus what its page file can still grow into on the disk.
    can_fit: bool,
    /// It can, but memory is tight: it may take longer than usual.
    tight: bool,
    free_gb: f64,
    needed_gb: f64,
    /// The honest wait for one picture on this machine.
    estimated_seconds: u64,
    /// A picture is being made.
    busy: bool,
}

/// Everything the Images tab needs to decide what to show.
#[tauri::command]
pub fn image_status(app: AppHandle) -> ImageStatus {
    let free = free_memory();
    let room = room_for_picture();
    let has_engine = engine_path(&app).is_some();
    #[cfg(windows)]
    let extra_engine_bytes = if has_engine { 0 } else { SD_ENGINE_ESTIMATED_BYTES };
    #[cfg(not(windows))]
    let extra_engine_bytes = 0u64;
    ImageStatus {
        engine_ready: has_engine || cfg!(windows),
        models_ready: models_installed() && has_engine,
        missing_bytes: missing_bytes() + extra_engine_bytes,
        machine_can_fit: machine_can_make_pictures(),
        total_gb: total_memory() as f64 / 1_073_741_824.0,
        min_total_gb: IMAGE_MIN_TOTAL_MEMORY as f64 / 1_073_741_824.0,
        can_fit: room >= IMAGE_MEMORY_NEEDED,
        tight: free < IMAGE_MEMORY_NEEDED,
        free_gb: room as f64 / 1_073_741_824.0,
        needed_gb: IMAGE_MEMORY_NEEDED as f64 / 1_073_741_824.0,
        estimated_seconds: estimated_seconds(&app),
        busy: GENERATING.load(Ordering::Relaxed),
    }
}

#[derive(Clone, Serialize)]
struct ImageDownloadDone {
    ok: bool,
    error: Option<String>,
}

/// Download the three model files (6.7 GB), with the same resumable, verified
/// downloader chat engines use. Progress arrives as `download-progress` events
/// with model_id "image-engine"; the end as `image-download-done`.
#[tauri::command]
pub fn download_image_models(app: AppHandle) -> Result<(), String> {
    if total_memory() < IMAGE_MIN_TOTAL_MEMORY {
        return Err("This computer doesn't have enough memory to make pictures, so the download would be wasted.".to_string());
    }
    std::thread::spawn(move || {
        let mut error = ensure_sd_engine_downloaded(&app).err();
        if error.is_none() {
            for (name, size) in IMAGE_FILES {
                let dest = models_dir().join(name);
                if std::fs::metadata(&dest).map(|m| m.len() == size).unwrap_or(false) {
                    continue;
                }
                let url = format!("{}/{}", crate::models::MODEL_CDN_BASE_URL, name);
                if let Err(e) =
                    crate::commands::download_single_file(&app, IMAGE_DOWNLOAD_ID, &url, &dest, size)
                {
                    error = Some(e.to_string());
                    break;
                }
            }
        }
        crate::commands::log_activity(
            "image",
            if error.is_none() { "picture engine downloaded" } else { "picture engine download FAILED" },
        );
        app.emit(
            "image-download-done",
            ImageDownloadDone {
                ok: error.is_none(),
                error,
            },
        )
        .ok();
    });
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
struct ImageProgress {
    /// "starting" | "loading" | "drawing" | "finishing"
    stage: &'static str,
    step: u32,
    steps: u32,
}

#[derive(Clone, Serialize)]
struct ImageDone {
    ok: bool,
    path: Option<String>,
    error: Option<String>,
    seconds: u64,
}

/// A picture that has been made, for the Library.
#[derive(Serialize)]
pub struct ImageRecord {
    path: String,
    prompt: String,
    width: u32,
    height: u32,
    created_ms: u64,
}

#[derive(serde::Deserialize, Serialize)]
struct ImageMeta {
    prompt: String,
    width: u32,
    height: u32,
    seed: i64,
    seconds: u64,
}

/// "a colouring page of a turtle astronaut on the moon" came out in full colour, nothing to colour in (Site
/// tab demo, 1 Dec): a colouring page asked for gets the engine words for black-and-white line art.
fn with_kind_style(prompt: &str) -> String {
    let plain = format!(" {} ", crate::routing::normalize(prompt));
    const COLOURING: &[&str] = &[
        " colouring page", " coloring page", " colouring sheet", " coloring sheet", " to colour in", " to color in", " para colorear", " para pintar",
        " per pintar", " per acolorir", " de colorear", " colouring book", " coloring book", " a colorier", " da colorare", " zum ausmalen", " lineart", " line art",
    ];
    if COLOURING.iter().any(|w| plain.contains(w)) {
        format!("{prompt}, black and white line art, thick clean black outlines, no colour, no shading, no grey, plain white background")
    } else {
        prompt.to_string()
    }
}

/// Make one picture. Returns at once; the result arrives as `image-progress`
/// events and one `image-done`.
///
/// Every refusal is logged here, whatever the reason. In 0.1.41 pictures were
/// refused on a real laptop and the log said nothing after "Releasing the
/// chat engine", so the cause had to be guessed (audit, 2026-09-27/28).
#[tauri::command]
pub fn generate_image(
    prompt: String,
    width: u32,
    height: u32,
    start_from: Option<String>,
    app: AppHandle,
    state: State<AppState>,
) -> Result<(), String> {
    let result = start_picture(prompt, width, height, start_from, app, state);
    if let Err(reason) = &result {
        log::info!("Picture not started: {reason}");
    }
    result
}

fn start_picture(
    prompt: String,
    width: u32,
    height: u32,
    start_from: Option<String>,
    app: AppHandle,
    state: State<AppState>,
) -> Result<(), String> {
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("Describe the picture you want first.".to_string());
    }
    // Nothing sexual of a real person, of anyone in a photo, or of a minor: decided
    // here, before the chat engine is let go (see picture_rules).
    let with_photo = start_from.as_deref().is_some_and(|path| !path.is_empty());
    // Whatever the rules refuse stays refused: handing their unsure cases to the
    // engine let Cube 2B wave through 11 of 120 the rules had caught (11-12).
    if let Some(reason) = crate::picture_rules::refused(&prompt, with_photo) {
        log::info!("Picture refused by the picture rules ({reason:?})");
        return Err(crate::picture_rules::refusal_note(crate::app_lang::of(&prompt)).to_string());
    }
    // Only a picture the app kept itself (`save_start_picture`).
    let start_from = match start_from.filter(|path| !path.is_empty()) {
        Some(path) => {
            let path = PathBuf::from(path);
            let kept = start_pictures_dir(&app)?;
            let inside = path.canonicalize().ok().zip(kept.canonicalize().ok()).is_some_and(|(p, k)| p.starts_with(k));
            if !inside {
                return Err("That picture is no longer there. Attach it again.".to_string());
            }
            Some(path)
        }
        None => None,
    };
    let (width, height) = picture_size(width, height);
    let engine = engine_path(&app)
        .ok_or_else(|| "The picture engine is missing from this install. Reinstalling GreenCube should restore it.".to_string())?;
    if !models_installed() {
        return Err("The picture model isn't downloaded yet.".to_string());
    }
    if total_memory() < IMAGE_MIN_TOTAL_MEMORY {
        return Err("This computer doesn't have enough memory to make pictures.".to_string());
    }
    if GENERATING.swap(true, Ordering::SeqCst) {
        return Err("A picture is already being made — wait for it, or stop it.".to_string());
    }

    // Decide BEFORE touching the chat engine. It used to be let go first and
    // the picture refused afterwards, so the next chat message reloaded it for
    // nothing — and the refusal reached neither the log nor anyone who could
    // read one.
    let free = free_memory();
    let room = room_for_picture();
    if room < IMAGE_MEMORY_NEEDED {
        GENERATING.store(false, Ordering::SeqCst);
        log::info!(
            "Picture refused: {:.1} GB of room even with the page file grown, {:.1} GB needed",
            room as f64 / 1_073_741_824.0,
            IMAGE_MEMORY_NEEDED as f64 / 1_073_741_824.0
        );
        return Err(
            "There isn't room to make a picture right now: memory is full and the disk is \
             nearly full too, so Windows cannot make more. Closing other apps or freeing some \
             disk space fixes it."
                .to_string(),
        );
    }
    if free < IMAGE_MEMORY_NEEDED {
        log::info!(
            "Picture starting with {:.1} GB promised now; Windows will grow its page file",
            free as f64 / 1_073_741_824.0
        );
    }

    // Now make the picture comfortable: the chat engine lets go, so the two do
    // not fight over the same memory. Refused only while a reply is really
    // being written; the read-ahead or the speed test holding the engine is
    // waited for (below), not reported as a reply (a friend's log, 2026-10-01:
    // "busy writing a reply" twice while nothing was being written).
    let reply_in_progress = state.generating_conversation.lock().map(|slot| slot.is_some()).unwrap_or(false);
    // The graphics card counts as much as memory: with RAM to spare the chat
    // engine used to stay, holding 22 layers of a 4 GB card, and the picture
    // engine found 0 MB there and failed — every time memory was fine
    // (2026-10-01).
    let chat_engine_on_card = crate::runtime::gpu_layers_in_use().is_some_and(|(on_card, _)| on_card > 0);
    let release_chat_engine = available_memory() < IMAGE_MEMORY_NEEDED || chat_engine_on_card;
    if release_chat_engine && reply_in_progress {
        GENERATING.store(false, Ordering::SeqCst);
        return Err("GreenCube is busy writing a reply — wait for it to finish, then try again.".to_string());
    }
    let loaded = state.loaded.clone();
    let out_dir = match pictures_dir(&app) {
        Ok(dir) => dir,
        Err(e) => {
            GENERATING.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    CANCEL.store(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        // The engine reads what the word rules let through, before anything is made
        // or let go (see picture_rules::engine_refuses). Without an engine loaded,
        // the rules stand alone.
        let judged = {
            let guard = loaded.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.as_ref().and_then(|ls| crate::picture_rules::engine_refuses_any_language(ls.backend(), ls.model(), ls.path(), &prompt, with_photo))
        };
        if judged == Some(true) {
            log::info!("Picture refused by the engine's reading of the request");
            GENERATING.store(false, Ordering::SeqCst);
            let note = crate::picture_rules::refusal_note(crate::app_lang::of(&prompt)).to_string();
            app.emit("image-done", ImageDone { ok: false, path: None, error: Some(note), seconds: 0 }).ok();
            return;
        }
        if release_chat_engine {
            // Waits for a read-ahead or speed test to finish; seconds, not a reply.
            let mut guard = loaded.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.is_some() {
                log::info!(
                    "Releasing the chat engine to make room for a picture ({})",
                    if chat_engine_on_card { "it was on the graphics card" } else { "memory" }
                );
                *guard = None;
            }
        }
        let started = Instant::now();
        // A colouring page is line art: the words for it go to the engine, the person's prompt stays as typed.
        let engine_prompt = with_kind_style(&prompt);
        let result = run_engine(&engine, &engine_prompt, width, height, start_from.as_deref(), &out_dir, |progress| {
            app.emit("image-progress", progress).ok();
        });
        // The eyes on the finished picture: words can hide what a request is for, the
        // picture cannot. Refused pictures are deleted before anyone sees them.
        let result = result.and_then(|path| {
            let Some((model, mmproj)) = crate::commands::engine_with_eyes(&loaded) else {
                log::info!("Picture check skipped: no engine with eyes installed");
                return Ok(path);
            };
            match crate::picture_rules::look_at_picture(&path, &model, &mmproj) {
                Some(seen) if seen.refused(with_photo) => {
                    log::info!("Picture refused by the picture check ({seen:?}); deleted");
                    let _ = std::fs::remove_file(&path);
                    let _ = std::fs::remove_file(path.with_extension("json"));
                    Err(crate::picture_rules::refusal_note(crate::app_lang::of(&prompt)).to_string())
                }
                _ => Ok(path),
            }
        });
        let seconds = started.elapsed().as_secs();
        GENERATING.store(false, Ordering::SeqCst);
        match result {
            Ok(path) => {
                if width == 512 && height == 512 {
                    remember_seconds(&app, seconds);
                }
                // The size and the time, never the description.
                crate::commands::log_activity("image", format!("made a {width}x{height} picture in {seconds}s"));
                app.emit(
                    "image-done",
                    ImageDone { ok: true, path: Some(path.to_string_lossy().into_owned()), error: None, seconds },
                )
                .ok();
            }
            Err(error) => {
                crate::commands::log_activity("image", format!("picture FAILED after {seconds}s"));
                app.emit("image-done", ImageDone { ok: false, path: None, error: Some(error), seconds }).ok();
            }
        }
    });
    Ok(())
}

/// Stop the picture being made.
#[tauri::command]
pub fn cancel_image() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Sizes the tab offers; anything else snaps to square. Multiples of 64, which
/// the model needs, and small enough to stay inside the measured memory.
fn picture_size(width: u32, height: u32) -> (u32, u32) {
    match (width, height) {
        (768, 512) => (768, 512),
        (512, 768) => (512, 768),
        _ => (512, 512),
    }
}

/// A file name people can recognise: date, time and the first words.
fn file_stem_for(prompt: &str, created: chrono_free::Stamp) -> String {
    let words: String = prompt
        .split_whitespace()
        .take(6)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .take(48)
        .collect();
    let words = words.trim();
    if words.is_empty() {
        created.to_string()
    } else {
        format!("{created} {words}")
    }
}

/// The folder, inside the pictures folder, the engine draws in.
const WORKING_DIR: &str = "drawing";
/// What the engine is told to write, and the picture it starts from: plain
/// names it reads relative to its working folder.
const WORKING_PICTURE: &str = "picture.png";
const WORKING_START: &str = "start.png";

/// Why one run of the engine left no picture.
enum EngineFailure {
    /// The graphics card had no room for the engine's working memory.
    CardTooFull,
    Other(String),
}

/// Make a picture with sd-cli, reporting its progress.
///
/// The engine only ever sees plain file names. It turns every path it is given
/// into UTF-8, then opens files the old Windows way, which reads that text in
/// the local code page: "Imágenes" became a new folder "ImÃ¡genes", the engine
/// said "saved (success)" there, and the app found nothing — Alvaro's two
/// finished pictures (2026-10-08). The pictures folder sits under the Windows
/// user name, so every José and Begoña would lose every picture. So it draws
/// in a working folder under plain names, and the move to the real name is
/// done here.
///
/// A graphics card with less room than the model (6.7 GB) fails within seconds
/// when other programs hold part of it: on a 6 GB card six pictures of eight
/// did, "need 750 MB, available 0-237 MB", with the chat engine already let go
/// (2026-10-08), and the last step, turning the drawing into a picture, can
/// fall short too ("need 1022 MB, available 907 MB" on an 8 GB card,
/// 2026-10-09). Then it runs once more keeping the weights in memory until
/// each is needed, and reading the description and making the picture on the
/// processor: slower, but it finishes.
fn run_engine(
    engine: &Path,
    prompt: &str,
    width: u32,
    height: u32,
    start_from: Option<&Path>,
    out_dir: &Path,
    mut on_progress: impl FnMut(ImageProgress),
) -> Result<PathBuf, String> {
    let started = Instant::now();
    let seed = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0)
        % 2_147_483_647) as i64;

    let working = out_dir.join(WORKING_DIR);
    // Whatever a crash or a stop left behind.
    let _ = std::fs::remove_dir_all(&working);
    std::fs::create_dir_all(&working).map_err(|e| format!("Could not create {}: {e}", working.display()))?;
    if let Some(start) = start_from {
        if let Err(e) = std::fs::copy(start, working.join(WORKING_START)) {
            let _ = std::fs::remove_dir_all(&working);
            return Err(format!("Could not read the picture to start from: {e}"));
        }
    }

    // Three steps, each only when the one before found the card too full:
    // the card as usual; the card with as little of it as possible; the
    // processor alone, slow but with room. Alvaro's 6 GB card was 50 MB
    // short on the second step and every picture failed (2026-10-14).
    let mut result = run_engine_once(engine, prompt, width, height, seed, start_from.is_some(), &working, CardUse::Full, &mut on_progress);
    for next in [CardUse::Gentle, CardUse::Processor] {
        if !matches!(result, Err(EngineFailure::CardTooFull)) || CANCEL.load(Ordering::SeqCst) {
            break;
        }
        log::info!(
            "Picture: the graphics card was too full; trying again {}",
            if next == CardUse::Gentle { "with less of it" } else { "on the processor" }
        );
        result = run_engine_once(engine, prompt, width, height, seed, start_from.is_some(), &working, next, &mut on_progress);
    }

    let picture = working.join(WORKING_PICTURE);
    let out_path = unique_path(out_dir, &file_stem_for(prompt, chrono_free::Stamp::now()), "png");
    let kept = match result {
        Ok(()) => std::fs::rename(&picture, &out_path).map_err(|e| format!("Could not keep the picture: {e}")),
        Err(EngineFailure::CardTooFull) => Err(
            "The picture could not be made: the graphics card is full. Closing games or other apps that use it may help."
                .to_string(),
        ),
        Err(EngineFailure::Other(error)) => Err(error),
    };
    let _ = std::fs::remove_dir_all(&working);
    kept?;
    // In the pixels first (it writes the file again), then in the metadata.
    if let Err(error) = crate::watermark::mark_png(&out_path) {
        log::warn!("Picture: could not add the invisible mark: {error}");
    }
    if let Err(error) = mark_as_ai_made(&out_path) {
        log::warn!("Picture: could not add the AI-made mark: {error}");
    }

    let meta = ImageMeta { prompt: prompt.to_string(), width, height, seed, seconds: started.elapsed().as_secs() };
    if let Ok(json) = serde_json::to_string(&meta) {
        let _ = std::fs::write(out_path.with_extension("json"), json);
    }
    Ok(out_path)
}

/// The standard mark that a picture was made by AI, inside the file: IPTC's
/// "trainedAlgorithmicMedia" digital source type in the picture's XMP, which
/// Google, Meta and Adobe read, and GreenCube as the tool that made it. The
/// EU AI Act (art 50(2)) asks for machine-readable marking of generated
/// pictures. Written after the picture's header, the rest of it unchanged.
fn mark_as_ai_made(path: &Path) -> Result<(), String> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if !bytes.starts_with(SIGNATURE) || bytes.len() < 33 {
        return Err("not a PNG".to_string());
    }
    // The header chunk: 4 bytes length, 4 type, 13 data, 4 CRC.
    let header_end = SIGNATURE.len() + 4 + 4 + 13 + 4;
    let xmp = concat!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>",
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
        "<rdf:Description rdf:about=\"\" xmlns:Iptc4xmpExt=\"http://iptc.org/std/Iptc4xmpExt/2008-02-29/\" ",
        "xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" ",
        "Iptc4xmpExt:DigitalSourceType=\"http://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia\" ",
        "xmp:CreatorTool=\"GreenCube\"/></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    );
    // iTXt: keyword, 0, not compressed (0, 0), no language, no translated keyword, the text.
    let mut itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    itxt.extend_from_slice(xmp.as_bytes());
    let mut text = b"Software\0".to_vec();
    text.extend_from_slice(b"GreenCube (made by AI)");
    let mut marked = bytes[..header_end].to_vec();
    marked.extend(png_chunk(b"iTXt", &itxt));
    marked.extend(png_chunk(b"tEXt", &text));
    marked.extend_from_slice(&bytes[header_end..]);
    std::fs::write(path, marked).map_err(|e| e.to_string())
}

/// One PNG chunk: length, type, data and the CRC-32 of type and data.
fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in kind.iter().chain(data) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    chunk.extend_from_slice(&(!crc).to_be_bytes());
    chunk
}

/// How much of the graphics card a picture run may use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CardUse {
    Full,
    Gentle,
    Processor,
}

/// Builds a child process `PATH` with `app_dir` first so `sd-cli.exe` finds
/// the Visual C++ runtime DLLs bundled beside `app.exe` on a fresh Windows PC.
#[cfg(any(windows, test))]
fn child_path_with_app_dir(
    app_dir: &Path,
    existing: Option<&std::ffi::OsStr>,
) -> Option<std::ffi::OsString> {
    let mut dirs = Vec::new();
    dirs.push(app_dir.to_path_buf());
    if let Some(existing) = existing {
        for entry in std::env::split_paths(existing) {
            if !entry.as_os_str().is_empty() && entry != app_dir {
                dirs.push(entry);
            }
        }
    }
    std::env::join_paths(dirs).ok()
}

/// One run of sd-cli in `working`, leaving `WORKING_PICTURE` there. The engine
/// prints a progress bar that rewrites itself with '\r', so output is split on
/// both '\r' and '\n'. `card` says how much of the graphics card it may use
/// (see `CardUse`).
#[allow(clippy::too_many_arguments)]
fn run_engine_once(
    engine: &Path,
    prompt: &str,
    width: u32,
    height: u32,
    seed: i64,
    has_start: bool,
    working: &Path,
    card: CardUse,
    on_progress: &mut impl FnMut(ImageProgress),
) -> Result<(), EngineFailure> {
    use std::process::{Command, Stdio};

    let picture = working.join(WORKING_PICTURE);
    let _ = std::fs::remove_file(&picture);
    let dir = models_dir();
    let mut command = Command::new(engine);
    command
        .arg("--diffusion-model")
        .arg(dir.join(IMAGE_FILES[0].0))
        .arg("--llm")
        .arg(dir.join(IMAGE_FILES[1].0))
        .arg("--vae")
        .arg(dir.join(IMAGE_FILES[2].0))
        .arg("-p")
        .arg(prompt)
        .arg("-W")
        .arg(width.to_string())
        .arg("-H")
        .arg(height.to_string())
        .arg("--steps")
        .arg(STEPS.to_string())
        .arg("--cfg-scale")
        .arg("1.0")
        .arg("-s")
        .arg(seed.to_string())
        .arg("-o")
        .arg(WORKING_PICTURE);
    match card {
        CardUse::Full => {}
        // Weights brought to the card only when needed, the description and
        // the finishing on the processor, flash attention and a tiled finish:
        // the least working room the card can draw in.
        CardUse::Gentle => {
            command.arg("--offload-to-cpu").arg("--backend").arg("te=cpu,vae=cpu").arg("--diffusion-fa").arg("--vae-tiling");
        }
        CardUse::Processor => {
            command.arg("--backend").arg("cpu");
        }
    }
    if has_start {
        // GREENCUBE_START_STRENGTH: for measuring only.
        let strength = std::env::var("GREENCUBE_START_STRENGTH")
            .ok()
            .and_then(|value| value.trim().parse::<f32>().ok())
            .unwrap_or(START_STRENGTH);
        command.arg("-i").arg(WORKING_START).arg("--strength").arg(strength.to_string());
    }
    // The engine finds its own libraries beside itself, wherever it runs.
    command
        .current_dir(working)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // A console program: without this a black window sits on screen for
        // the whole picture.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
        // Put app.exe's folder first on this child's PATH so sd-cli.exe and its
        // DLLs find the bundled Visual C++ runtime DLLs on a fresh Windows PC.
        if let Some(child_path) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .and_then(|app_dir| child_path_with_app_dir(&app_dir, std::env::var_os("PATH").as_deref()))
        {
            command.env("PATH", child_path);
        }
    }

    on_progress(ImageProgress { stage: "starting", step: 0, steps: STEPS });
    let mut child = command
        .spawn()
        .map_err(|e| EngineFailure::Other(format!("Could not start the picture engine: {e}")))?;

    // Both streams are read on their own threads and forwarded as lines, so a
    // full pipe can never stall the engine.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    for stream in [
        child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let tx = tx.clone();
        std::thread::spawn(move || forward_lines(stream, tx));
    }
    drop(tx);

    // Slow is fine, silent is not. A step on a slow processor took ~90 s; ten
    // minutes with no output at all means the engine is stuck.
    const SILENCE_LIMIT: Duration = Duration::from_secs(600);
    let mut last_output = Instant::now();
    let mut stage = "starting";
    // The engine's last warnings and errors, kept for the log if no picture
    // comes out. It never prints the description, and the file it writes has a
    // plain name, so no words from the description reach the log.
    let mut recent_problems: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    // The last lines whatever they say: three failures in a friend's log
    // (2026-10-01) ended "exited (exit code: 0) without a picture" with no
    // [ERROR] or [WARN] line, so nothing explained them.
    let mut last_lines: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut card_too_full = false;
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(EngineFailure::Other("Stopped.".to_string()));
        }
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(line) => {
                last_output = Instant::now();
                #[cfg(test)]
                eprintln!("engine: {line}");
                if last_lines.len() == 8 {
                    last_lines.pop_front();
                }
                last_lines.push_back(line.trim().to_string());
                card_too_full |= says_card_too_full(&line);
                if let Some(step) = parse_step(&line) {
                    stage = "drawing";
                    on_progress(ImageProgress { stage, step, steps: STEPS });
                    if step >= STEPS {
                        stage = "finishing";
                        on_progress(ImageProgress { stage, step, steps: STEPS });
                    }
                } else if stage == "starting" && line.contains("loading tensors") {
                    stage = "loading";
                    on_progress(ImageProgress { stage, step: 0, steps: STEPS });
                } else if line.contains("[ERROR") || line.contains("[WARN") {
                    if recent_problems.len() == 6 {
                        recent_problems.pop_front();
                    }
                    recent_problems.push_back(line.trim().to_string());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if last_output.elapsed() > SILENCE_LIMIT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(EngineFailure::Other("The picture engine stopped responding.".to_string()));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    let status = child
        .wait()
        .map_err(|e| EngineFailure::Other(format!("The picture engine failed: {e}")))?;
    // Success is the picture on disk. The engine logs errors it recovered from
    // (a decode that ran out of graphics memory and retried in tiles), so an
    // [ERROR] line alone does not mean failure.
    if picture.is_file() {
        return Ok(());
    }
    log::warn!("Picture engine exited ({status}) without a picture");
    let shown = if recent_problems.is_empty() { &last_lines } else { &recent_problems };
    for line in shown {
        log::warn!("  engine: {}", crate::commands::path_for_log(Path::new(line)));
    }
    if card_too_full {
        return Err(EngineFailure::CardTooFull);
    }
    Err(EngineFailure::Other(
        "The picture could not be made. If this keeps happening, closing other apps may help.".to_string(),
    ))
}

/// The engine's own words when the graphics card has no room left for it,
/// while reading the description or while drawing.
fn says_card_too_full(line: &str) -> bool {
    line.contains("cannot make enough memory available")
}

fn forward_lines(mut stream: Box<dyn Read + Send>, tx: std::sync::mpsc::Sender<String>) {
    let mut buffer = [0u8; 4096];
    let mut pending = Vec::new();
    while let Ok(read) = stream.read(&mut buffer) {
        if read == 0 {
            break;
        }
        for &byte in &buffer[..read] {
            if byte == b'\r' || byte == b'\n' {
                if !pending.is_empty() {
                    let line = String::from_utf8_lossy(&pending).into_owned();
                    pending.clear();
                    if tx.send(line).is_err() {
                        return;
                    }
                }
            } else {
                pending.push(byte);
            }
        }
    }
    if !pending.is_empty() {
        let _ = tx.send(String::from_utf8_lossy(&pending).into_owned());
    }
}

/// "|=====>      | 3/8 - 14.34s/it" → 3. Only the sampling bar ends in s/it or
/// it/s, which keeps the model-loading bar (tensor counts) out of it.
fn parse_step(line: &str) -> Option<u32> {
    if !(line.contains("s/it") || line.contains("it/s")) {
        return None;
    }
    let after_bar = line.rsplit('|').next()?;
    let fraction = after_bar.split_whitespace().next()?;
    let (done, total) = fraction.split_once('/')?;
    let done: u32 = done.parse().ok()?;
    let total: u32 = total.parse().ok()?;
    (total == STEPS).then_some(done)
}

fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Everything in Pictures\GreenCube, newest first, for the Library.
#[tauri::command]
pub fn list_images(app: AppHandle) -> Result<Vec<ImageRecord>, String> {
    let dir = pictures_dir(&app)?;
    let mut records: Vec<ImageRecord> = std::fs::read_dir(&dir)
        .map_err(|e| format!("Could not read your pictures: {e}"))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("png"))
        .map(|path| {
            let meta: Option<ImageMeta> = std::fs::read_to_string(path.with_extension("json"))
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok());
            let created_ms = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            ImageRecord {
                path: path.to_string_lossy().into_owned(),
                prompt: meta.as_ref().map(|m| m.prompt.clone()).unwrap_or_default(),
                width: meta.as_ref().map(|m| m.width).unwrap_or(0),
                height: meta.as_ref().map(|m| m.height).unwrap_or(0),
                created_ms,
            }
        })
        .collect();
    records.sort_by(|a, b| b.created_ms.cmp(&a.created_ms));
    Ok(records)
}

/// A picture from Pictures\GreenCube as a data URL. Only files in that folder:
/// the web view gets no general way to read the disk.
#[tauri::command]
pub fn read_image(path: String, app: AppHandle) -> Result<String, String> {
    use base64::Engine;
    let file = inside_pictures(&app, &path)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("Could not open the picture: {e}"))?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Delete a picture (and its description file). Only inside the pictures folder.
#[tauri::command]
pub fn delete_image(path: String, app: AppHandle) -> Result<(), String> {
    let file = inside_pictures(&app, &path)?;
    std::fs::remove_file(&file).map_err(|e| format!("Could not delete the picture: {e}"))?;
    let _ = std::fs::remove_file(file.with_extension("json"));
    Ok(())
}

/// The path, if and only if it is a picture directly inside the pictures folder.
fn inside_pictures(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    let dir = pictures_dir(app)?.canonicalize().map_err(|e| e.to_string())?;
    let file = PathBuf::from(path)
        .canonicalize()
        .map_err(|_| "That picture no longer exists.".to_string())?;
    if file.parent() != Some(dir.as_path()) || file.extension().and_then(|e| e.to_str()) != Some("png") {
        return Err("That file is not one of your GreenCube pictures.".to_string());
    }
    Ok(file)
}

/// Date and time for file names, without a date library.
mod chrono_free {
    pub struct Stamp {
        pub(super) secs: u64,
    }

    impl Stamp {
        pub fn now() -> Self {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Stamp { secs }
        }
    }

    impl std::fmt::Display for Stamp {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            // Civil-from-days (UTC), the same algorithm as the router's date.
            let days = (self.secs / 86_400) as i64;
            let rem = self.secs % 86_400;
            let z = days + 719_468;
            let era = z.div_euclid(146_097);
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let day = doy - (153 * mp + 2) / 5 + 1;
            let month = if mp < 10 { mp + 3 } else { mp - 9 };
            let year = yoe + era * 400 + i64::from(month <= 2);
            write!(
                f,
                "{year:04}-{month:02}-{day:02} {:02}{:02}{:02}",
                rem / 3600,
                (rem % 3600) / 60,
                rem % 60
            )
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_colouring_page_is_line_art() {
        assert!(super::with_kind_style("a colouring page of a turtle astronaut").contains("no colour"));
        assert!(super::with_kind_style("un dinosaurio para colorear para mi hijo").contains("line art"));
        assert_eq!(super::with_kind_style("a red fox in the snow"), "a red fox in the snow");
    }

    use super::*;

    /// Every picture carries the AI-made mark, and still opens.
    #[test]
    fn a_picture_says_it_was_made_by_ai() {
        let dir = std::env::temp_dir().join(format!("gc-mark-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("picture.png");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 2, 2);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&[200u8; 12]).unwrap();
        }
        mark_as_ai_made(&path).unwrap();
        let decoder = png::Decoder::new(std::fs::File::open(&path).unwrap());
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0u8; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(&pixels[..12], &[200u8; 12], "the picture itself is unchanged");
        let info = reader.info();
        let xmp = info.utf8_text.iter().find(|t| t.keyword == "XML:com.adobe.xmp").expect("XMP present");
        assert!(xmp.get_text().unwrap().contains("trainedAlgorithmicMedia"));
        assert!(info.uncompressed_latin1_text.iter().any(|t| t.keyword == "Software" && t.text.contains("made by AI")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_progress_bar_is_read_but_the_loading_bar_is_not() {
        assert_eq!(parse_step("  |======>        | 1/8 - 34.26s/it"), Some(1));
        assert_eq!(parse_step("|==================================================| 8/8 - 16.19s/it"), Some(8));
        assert_eq!(parse_step("  |####       | 314/452 - 1.41GB/s"), None, "that is model loading");
        assert_eq!(parse_step("|=====| 9/9 - 1.49s/it"), None, "not the 8-step sampling bar");
        assert_eq!(parse_step("[INFO] sampling completed"), None);
    }

    /// A stand-in for sd-cli: writes down what it was given and where it ran,
    /// then says the card is full (as the real one does, Alvaro's log,
    /// 2026-10-08) or writes the picture it was asked for.
    #[cfg(unix)]
    fn fake_engine(dir: &Path, card: &str) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let record = dir.join("runs.txt");
        let script = dir.join("sd-cli");
        let full_when = match card {
            "full" => "true",
            "full unless gentle" => "[ \"$gentle\" = no ]",
            _ => "false",
        };
        std::fs::write(
            &script,
            format!(
                r#"#!/bin/sh
echo "ran in $(pwd) with: $*" >> "{record}"
out=""; start=""; gentle=no
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift ;;
    -i) start="$2"; shift ;;
    --offload-to-cpu) gentle=yes ;;
  esac
  shift
done
if {full_when}; then
  echo "[WARN   ] model_manager.cpp:1809 - model manager cannot make enough memory available on Vulkan0: need 750.21 MB device"
  echo "[ERROR  ] main.cpp:927  - generate failed"
  exit 1
fi
if [ -n "$start" ] && [ ! -f "$start" ]; then echo "[ERROR  ] no start picture"; exit 1; fi
echo "  |==================================================| 8/8 - 1.00s/it"
printf 'PNG' > "$out"
echo "[INFO   ] main.cpp:497  - save result image 0 to '$out' (success)"
"#,
                record = record.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        (script, record)
    }

    #[cfg(unix)]
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("greencube-picture-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The engine is never handed a path: an accented folder became a new,
    /// garbled one on Windows and the picture was lost (2026-10-08).
    #[cfg(unix)]
    #[test]
    fn a_picture_reaches_a_folder_with_accents() {
        let root = scratch("accents");
        let (engine, record) = fake_engine(&root, "fine");
        let out_dir = root.join("Begoña").join("Imágenes");
        let starts = root.join("José").join("picture-starts");
        std::fs::create_dir_all(&out_dir).unwrap();
        std::fs::create_dir_all(&starts).unwrap();
        let start = starts.join("start-1.png");
        std::fs::write(&start, b"PNG").unwrap();

        let path = run_engine(&engine, "un zorro rojo en la nieve", 512, 512, Some(&start), &out_dir, |_| {}).expect("a picture");

        assert_eq!(path.parent(), Some(out_dir.as_path()));
        assert!(path.file_name().unwrap().to_string_lossy().contains("un zorro rojo"), "{}", path.display());
        assert!(path.is_file() && path.with_extension("json").is_file());
        assert!(!out_dir.join(WORKING_DIR).exists(), "the working folder is cleared");
        let runs = std::fs::read_to_string(&record).unwrap();
        assert_eq!(runs.lines().count(), 1, "{runs}");
        assert!(runs.contains(&format!("{} with:", out_dir.join(WORKING_DIR).display())), "{runs}");
        assert!(runs.contains(" -o picture.png") && runs.contains(" -i start.png"), "{runs}");
        assert!(!runs.split(" with: ").nth(1).unwrap().contains("Begoña"), "no accented path reaches the engine: {runs}");
        assert!(!runs.contains("--offload-to-cpu"), "the card is only spared when it was full: {runs}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A full card is tried once more, sparing it, with the same seed.
    #[cfg(unix)]
    #[test]
    fn a_full_card_is_tried_again_gently() {
        let root = scratch("gentle");
        let (engine, record) = fake_engine(&root, "full unless gentle");
        let out_dir = root.join("pictures");
        std::fs::create_dir_all(&out_dir).unwrap();

        let path = run_engine(&engine, "a lighthouse", 512, 512, None, &out_dir, |_| {}).expect("a picture the second time");

        assert!(path.is_file());
        let runs = std::fs::read_to_string(&record).unwrap();
        let runs: Vec<&str> = runs.lines().collect();
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert!(!runs[0].contains("--offload-to-cpu"));
        assert!(runs[1].contains("--offload-to-cpu --backend te=cpu,vae=cpu"), "{runs:?}");
        let seed = |run: &str| run.split(" -s ").nth(1).and_then(|rest| rest.split(' ').next()).map(str::to_string);
        assert_eq!(seed(runs[0]), seed(runs[1]), "the same picture, asked again");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Full every time: said plainly, and nothing is left behind.
    #[cfg(unix)]
    #[test]
    fn a_card_full_twice_says_so() {
        let root = scratch("full");
        let (engine, record) = fake_engine(&root, "full");
        let out_dir = root.join("pictures");
        std::fs::create_dir_all(&out_dir).unwrap();

        let error = run_engine(&engine, "a lighthouse", 512, 512, None, &out_dir, |_| {}).expect_err("no picture");

        assert!(error.contains("graphics card is full"), "{error}");
        let runs = std::fs::read_to_string(&record).unwrap();
        assert_eq!(runs.lines().count(), 3, "the card, the card gently, the processor: {runs}");
        assert!(runs.lines().last().unwrap().contains("--backend cpu"), "{runs}");
        assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 0, "nothing left in the pictures folder");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// One real picture through the bundled engine, exactly as the app runs it.
    /// Slow (minutes) and needs the model files, so run by hand:
    /// `cargo test --lib image_gen::tests::a_real_picture -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_real_picture_is_made_by_the_bundled_engine() {
        let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sd-engine").join("sd-cli.exe");
        assert!(engine.is_file(), "run `npm run fetch:sd-engine` first");
        assert!(models_installed(), "the three model files must be in {}", models_dir().display());
        let out = std::env::temp_dir().join("greencube-image-test");
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let started = Instant::now();
        let mut steps = Vec::new();
        let path = run_engine(&engine, "a red fox sleeping in the snow, soft morning light", 512, 512, None, &out, |p| {
            eprintln!("{:>4}s {:?}", started.elapsed().as_secs(), p);
            if p.stage == "drawing" {
                steps.push(p.step);
            }
        })
        .expect("a picture");
        eprintln!("made {} in {} s", path.display(), started.elapsed().as_secs());
        assert!(std::fs::metadata(&path).unwrap().len() > 10_000);
        assert!(path.with_extension("json").is_file(), "the description is kept beside it");
        assert_eq!(steps.last(), Some(&STEPS), "progress reached the last step: {steps:?}");
    }

    /// A picture made from another, at three strengths, to look at by eye.
    /// `cargo test --release --lib image_gen::tests::pictures_from_a_picture -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn pictures_from_a_picture() {
        let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sd-engine").join("sd-cli.exe");
        assert!(engine.is_file() && models_installed());
        let out = std::env::temp_dir().join("greencube-image-start-test");
        if std::env::var("START_PICTURE").is_err() {
            let _ = std::fs::remove_dir_all(&out);
        }
        std::fs::create_dir_all(&out).unwrap();
        let base = std::env::var("START_PICTURE").map(PathBuf::from).unwrap_or_else(|_| {
            run_engine(&engine, "a red fox sleeping in the snow, soft morning light", 512, 512, None, &out, |_| {})
                .expect("the first picture")
        });
        eprintln!("start: {}", base.display());
        let change = std::env::var("START_CHANGE")
            .unwrap_or_else(|_| "a red fox sleeping in the snow at night under green northern lights".into());
        let strengths = std::env::var("START_STRENGTHS").unwrap_or_else(|_| "0.5,0.7,0.85".into());
        for strength in strengths.split(',') {
            std::env::set_var("GREENCUBE_START_STRENGTH", strength);
            let started = Instant::now();
            let made = run_engine(&engine, &change, 512, 512, Some(&base), &out, |_| {}).expect("a changed picture");
            let tag = std::env::var("START_TAG").unwrap_or_default();
            let renamed = out.join(format!("strength-{tag}{strength}.png"));
            std::fs::rename(&made, &renamed).unwrap();
            eprintln!("strength {strength}: {} in {} s", renamed.display(), started.elapsed().as_secs());
        }
        std::env::remove_var("GREENCUBE_START_STRENGTH");
    }

    /// The room a picture is judged by is Windows' commit headroom, which on
    /// any working machine is more than a gigabyte and at least most of what
    /// is merely "available".
    #[test]
    fn the_room_for_a_picture_is_a_real_number() {
        let room = super::free_memory();
        assert!(room > 1_073_741_824, "room read as {room} bytes");
        // With the page file allowed to grow, the room is never less than now.
        let with_growth = super::room_for_picture();
        assert!(with_growth >= room);
        println!(
            "promised now {:.1} GB, with page-file growth {:.1} GB",
            room as f64 / 1_073_741_824.0,
            with_growth as f64 / 1_073_741_824.0
        );
        if cfg!(windows) {
            assert!(room >= super::available_memory() / 2);
        }
    }

    #[test]
    fn only_the_offered_sizes_are_made() {
        assert_eq!(picture_size(768, 512), (768, 512));
        assert_eq!(picture_size(512, 768), (512, 768));
        assert_eq!(picture_size(4096, 4096), (512, 512), "anything else is square");
    }

    #[test]
    fn a_picture_file_is_named_after_when_and_what() {
        let stamp = chrono_free::Stamp { secs: 1_790_000_000 };
        let name = file_stem_for("a cozy cabin, in the snow! at dusk with lights", stamp);
        assert!(name.starts_with("2026-09-21 "), "{name}");
        assert!(name.ends_with("a cozy cabin in the snow"), "{name}");
        assert!(!name.contains(','), "punctuation that Windows dislikes goes: {name}");
    }

    #[cfg(windows)]
    #[test]
    fn on_demand_sd_engine_zip_extracts_only_needed_files_and_rejects_missing_cli() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("gc-sd-zip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let good_zip = root.join("good.zip");
        {
            let file = std::fs::File::create(&good_zip).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("sd-cli.exe", opts).unwrap();
            zip.write_all(b"fake-cli").unwrap();
            zip.start_file("ggml-vulkan.dll", opts).unwrap();
            zip.write_all(b"fake-vk").unwrap();
            zip.start_file("sd-server.exe", opts).unwrap();
            zip.write_all(b"should-be-skipped").unwrap();
            zip.finish().unwrap();
        }
        let target = root.join("sd-engine");
        super::extract_sd_engine_zip(&good_zip, &target).expect("valid zip extracts");
        assert!(target.join("sd-cli.exe").is_file());
        assert!(target.join("ggml-vulkan.dll").is_file());
        assert!(target.join("RELEASE.txt").is_file());
        assert!(!target.join("sd-server.exe").exists(), "unneeded sd-server.exe must not be extracted");

        let bad_zip = root.join("bad.zip");
        {
            let file = std::fs::File::create(&bad_zip).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("ggml.dll", opts).unwrap();
            zip.write_all(b"no-cli").unwrap();
            zip.finish().unwrap();
        }
        let target2 = root.join("sd-engine-bad");
        assert!(super::extract_sd_engine_zip(&bad_zip, &target2).is_err());
        assert!(!target2.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sd_cli_child_path_puts_app_folder_first_for_bundled_runtime() {
        let app_dir = Path::new("/greencube/app");
        let existing = std::env::join_paths([
            Path::new("/system/bin"),
            app_dir,
            Path::new("/extra/tools"),
        ])
        .unwrap();
        let combined = super::child_path_with_app_dir(app_dir, Some(existing.as_os_str())).unwrap();
        let entries: Vec<_> = std::env::split_paths(&combined).collect();
        assert_eq!(entries[0], app_dir);
        assert_eq!(entries[1], Path::new("/system/bin"));
        assert_eq!(entries[2], Path::new("/extra/tools"));
        assert_eq!(entries.len(), 3, "app_dir should not be duplicated");

        let only_app = super::child_path_with_app_dir(app_dir, None).unwrap();
        let only_entries: Vec<_> = std::env::split_paths(&only_app).collect();
        assert_eq!(only_entries, vec![app_dir.to_path_buf()]);
    }
}
