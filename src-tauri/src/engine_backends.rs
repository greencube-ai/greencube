//! Which llama.cpp engine runs on this computer: CUDA on NVIDIA cards, Vulkan
//! on every other card, the processor always. Only in builds with the
//! `dynamic-backends` feature, where the engine ships as separate pieces:
//!
//! - beside app.exe: llama.dll, llama-common.dll, ggml.dll, ggml-base.dll (the core);
//! - `engine/`: every processor variant (ggml-cpu-*.dll), the best one loads;
//! - `engine/vulkan/`: ggml-vulkan.dll;
//! - `C:\models\engines\<CUDA_PACK.folder>`: ggml-cuda.dll and the NVIDIA
//!   libraries it needs, downloaded once on computers with an NVIDIA card.
//!
//! Only ONE graphics engine is ever loaded. With both, llama.cpp lists the
//! same NVIDIA card twice (CUDA0 and Vulkan0) and splits the model across the
//! two as if they were different cards.
//!
//! CUDA is tried first when its pack is here and the model last used fits on the
//! card whole (cuda_check.rs); if it loads no device (no driver, a driver too old
//! for the pack), Vulkan loads instead, as on any other computer. A downloaded
//! pack is used from the next start, because the engine is chosen once, before
//! the first model loads.

#[cfg(feature = "dynamic-backends")]
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The CUDA engine for this build's llama.cpp, built by build-cuda-engine.yml and
/// served from models.greencube.app/engines/. A pack from another llama.cpp does not
/// fit, and nothing in llama.cpp refuses it, so its folder ends with the version of
/// llama-cpp-sys-2, which names the llama.cpp inside (`0.1.162-b13604`). None: NVIDIA
/// computers use Vulkan, and scripts/check-release-version.mjs stops a release.
/// The uploaded pack holds Windows libraries.
#[cfg(not(windows))]
pub static CUDA_PACK: Option<CudaPack> = None;
#[cfg(windows)]
pub static CUDA_PACK: Option<CudaPack> = Some(CudaPack {
    folder: "cuda12-r2-llama-cpp-sys-2-0.1.162-b13604",
    sha256: "0d5adb50acfc4c4904dc040139aafb52a1c69fc35cebfb918da2d41b2e624458",
    bytes: 783_942_530,
});

pub struct CudaPack {
    /// Folder under C:\models\engines, and the zip's name on the server.
    pub folder: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

#[cfg(windows)]
const CUDA_LIB_NAME: &str = "ggml-cuda.dll";
#[cfg(target_os = "linux")]
const CUDA_LIB_NAME: &str = "libggml-cuda.so";
#[cfg(not(any(windows, target_os = "linux")))]
const CUDA_LIB_NAME: &str = "libggml-cuda.dylib";

impl CudaPack {
    pub fn url(&self) -> String {
        format!("https://models.greencube.app/engines/{}.zip", self.folder)
    }

    pub fn dir(&self) -> PathBuf {
        crate::models::models_dir().join("engines").join(self.folder)
    }

    /// Unpacked and complete: the zip is extracted into a temporary folder and
    /// renamed into place only when every file is out.
    pub fn installed(&self) -> bool {
        self.dir().join(CUDA_LIB_NAME).is_file()
    }
}

/// Folder name for the portable AMD ROCm 10.0 / HIP pack matching this llama-cpp-sys-2 ABI.
pub const HIP_PACK_FOLDER: &str = "rocm-10.0-llama-cpp-sys-2-0.1.162-b13604";

/// Folder name for the Snapdragon X Windows ARM64 OpenCL Adreno pack matching this ABI.
pub const OPENCL_ADRENO_PACK_FOLDER: &str = "opencl-adreno-arm64-llama-cpp-sys-2-0.1.162-b13604";

#[cfg(all(feature = "dynamic-backends", windows))]
const HIP_LIB_NAME: &str = "ggml-hip.dll";
#[cfg(all(feature = "dynamic-backends", target_os = "linux"))]
const HIP_LIB_NAME: &str = "libggml-hip.so";
#[cfg(all(feature = "dynamic-backends", not(any(windows, target_os = "linux"))))]
const HIP_LIB_NAME: &str = "libggml-hip.dylib";

#[cfg(all(feature = "dynamic-backends", windows))]
const OPENCL_LIB_NAME: &str = "ggml-opencl.dll";
#[cfg(all(feature = "dynamic-backends", target_os = "linux"))]
const OPENCL_LIB_NAME: &str = "libggml-opencl.so";
#[cfg(all(feature = "dynamic-backends", not(any(windows, target_os = "linux"))))]
const OPENCL_LIB_NAME: &str = "libggml-opencl.dylib";

/// Optional on-demand vendor engine pack (AMD HIP or Snapdragon Adreno OpenCL).
/// Stays `None` until the signed/verified zip is hosted on `models.greencube.app/engines/`.
/// Pre-placed packs under `models/engines/<folder>/` (or `GREENCUBE_HIP_PACK_DIR` /
/// `GREENCUBE_OPENCL_PACK_DIR`) still load automatically when the hardware allowlist passes.
pub struct VendorPack {
    pub label: &'static str,
    pub folder: &'static str,
    pub lib_name: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

impl VendorPack {
    pub fn url(&self) -> String {
        format!("https://models.greencube.app/engines/{}.zip", self.folder)
    }

    pub fn dir(&self) -> PathBuf {
        crate::models::models_dir().join("engines").join(self.folder)
    }

    pub fn installed(&self) -> bool {
        self.dir().join(self.lib_name).is_file()
    }
}

pub static HIP_PACK: Option<VendorPack> = None;
pub static OPENCL_ADRENO_PACK: Option<VendorPack> = None;

#[cfg(feature = "dynamic-backends")]
fn installed_pack_dir(env_override: &str, folder: &str, lib_name: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(env_override).map(PathBuf::from) {
        if dir.join(lib_name).is_file() {
            return Some(dir);
        }
    }
    let dir = crate::models::models_dir().join("engines").join(folder);
    dir.join(lib_name).is_file().then_some(dir)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuEngine {
    Cuda,
    Hip,
    OpenCl,
    Vulkan,
}

impl GpuEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cuda => "CUDA",
            Self::Hip => "HIP",
            Self::OpenCl => "OpenCL",
            Self::Vulkan => "Vulkan",
        }
    }
}

static CHOSEN: OnceLock<Option<GpuEngine>> = OnceLock::new();

/// The graphics engine loaded at startup, if any. Without the feature the
/// engine is linked in, and it is Vulkan.
pub fn gpu_engine() -> Option<GpuEngine> {
    if cfg!(feature = "dynamic-backends") {
        *CHOSEN.get_or_init(load)
    } else if cfg!(feature = "vulkan") {
        Some(GpuEngine::Vulkan)
    } else {
        None
    }
}

/// Load the engine's pieces. Call before the first `LlamaBackend::init`;
/// every later call does nothing.
pub fn ensure_loaded() {
    let _ = gpu_engine();
}

#[cfg(feature = "dynamic-backends")]
fn load() -> Option<GpuEngine> {
    use llama_cpp_2::llama_backend::load_backends_from_path;

    if let Some(pack) = CUDA_PACK.as_ref() {
        std::thread::spawn(move || remove_other_packs(pack));
    }

    let Some(engine_dir) = engine_dir() else {
        // A development build run from target/: everything sits together in
        // llama-cpp-sys-2's own folder, Vulkan included.
        log::info!("Engine pieces not beside the app; loading the build's own folder");
        llama_cpp_2::llama_backend::load_backends();
        return has_device("Vulkan").then_some(GpuEngine::Vulkan);
    };

    // The processor first: it is always there, and it is what everything
    // falls back to.
    load_backends_from_path(&engine_dir);

    if crate::hardware::nvidia_adapter_present() {
        if let Some(pack) = CUDA_PACK.as_ref().filter(|pack| pack.installed()) {
            if let Err(why) = crate::cuda_check::runs_here() {
                log::warn!("Not using the CUDA engine: {why}; using Vulkan");
            } else if crate::cuda_check::keeps_failing() {
                log::warn!("Not using the CUDA engine: the last starts on it crashed or failed before an answer; using Vulkan");
            } else if let Some(model) = crate::cuda_check::does_not_fit() {
                log::info!("Not using the CUDA engine: not every layer of {model} fits on the card, and more of them fit with Vulkan");
            } else {
                crate::cuda_check::while_loading(|| load_with_dependencies_from(&pack.dir()));
                if has_device("CUDA") {
                    log::info!("Graphics engine: CUDA ({})", pack.folder);
                    return Some(GpuEngine::Cuda);
                }
                log::warn!("The CUDA engine found no card it can use; using Vulkan");
            }
        }
    }

    if crate::hardware::amd_adapter_present() {
        let folder = HIP_PACK.as_ref().map_or(HIP_PACK_FOLDER, |p| p.folder);
        if let Some(hip_dir) = installed_pack_dir("GREENCUBE_HIP_PACK_DIR", folder, HIP_LIB_NAME) {
            if let Err(why) = crate::hip_check::runs_here() {
                log::info!("Not using the AMD HIP engine: {why}; using Vulkan");
            } else if crate::hip_check::pack_keeps_failing() {
                log::warn!("Not using the AMD HIP engine: recent starts crashed or failed before an answer; using Vulkan");
            } else {
                crate::hip_check::while_loading(|| {
                    crate::hip_check::preload_windows_hip_dlls(&hip_dir);
                    load_with_dependencies_from(&hip_dir);
                });
                if has_device("ROCm") || has_device("HIP") {
                    log::info!("Graphics engine: AMD HIP ({})", hip_dir.display());
                    return Some(GpuEngine::Hip);
                }
                log::warn!("The AMD HIP engine found no supported card; using Vulkan");
            }
        }
    }

    if crate::hardware::snapdragon_adreno_adapter_present() {
        let folder = OPENCL_ADRENO_PACK
            .as_ref()
            .map_or(OPENCL_ADRENO_PACK_FOLDER, |p| p.folder);
        if let Some(ocl_dir) = installed_pack_dir("GREENCUBE_OPENCL_PACK_DIR", folder, OPENCL_LIB_NAME) {
            load_with_dependencies_from(&ocl_dir);
            if has_device("OpenCL") {
                log::info!("Graphics engine: Snapdragon OpenCL ({})", ocl_dir.display());
                return Some(GpuEngine::OpenCl);
            }
            log::warn!("The OpenCL Adreno engine found no supported GPU; falling back");
        }
    }

    load_backends_from_path(&engine_dir.join("vulkan"));
    if has_device("Vulkan") {
        log::info!("Graphics engine: Vulkan");
        Some(GpuEngine::Vulkan)
    } else {
        log::info!("No graphics engine: the processor only");
        None
    }
}

#[cfg(not(feature = "dynamic-backends"))]
fn load() -> Option<GpuEngine> {
    None
}

/// `engine/` beside app.exe, when the installer put it there.
#[cfg(feature = "dynamic-backends")]
fn engine_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("engine");
    dir.is_dir().then_some(dir)
}

#[cfg(feature = "dynamic-backends")]
fn has_device(backend: &str) -> bool {
    llama_cpp_2::list_llama_ggml_backend_devices()
        .iter()
        .any(|device| device.backend.eq_ignore_ascii_case(backend))
}

/// ggml-cuda.dll needs cudart, cublas and cublasLt, which sit beside it, not
/// beside app.exe. Windows looks for a library's own dependencies in the
/// program's folder, so point it at the pack's folder for the length of the
/// load.
#[cfg(feature = "dynamic-backends")]
fn load_with_dependencies_from(dir: &Path) {
    #[cfg(windows)]
    {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::System::LibraryLoader::SetDllDirectoryW;
        let wide = HSTRING::from(dir.as_os_str());
        // SAFETY: plain Win32 calls; `wide` outlives the first, and a null
        // path restores Windows' usual search order.
        let _ = unsafe { SetDllDirectoryW(PCWSTR(wide.as_ptr())) };
        llama_cpp_2::llama_backend::load_backends_from_path(dir);
        let _ = unsafe { SetDllDirectoryW(PCWSTR::null()) };
    }
    #[cfg(not(windows))]
    llama_cpp_2::llama_backend::load_backends_from_path(dir);
}

/// On a computer with an NVIDIA card, fetch the CUDA engine once, in the
/// background, so the next start uses it. Called when a model fits on the card
/// (cuda_check::model_loaded); tried once per start. Checked against its
/// SHA-256 before anything is unpacked; a failed or partial download leaves
/// nothing behind.
pub fn fetch_cuda_engine_in_background() {
    if !cfg!(feature = "dynamic-backends") || !crate::hardware::nvidia_adapter_present() {
        return;
    }
    let Some(pack) = CUDA_PACK.as_ref() else { return };
    if pack.installed() || crate::cuda_check::keeps_failing() {
        return;
    }
    static TRIED: std::sync::Once = std::sync::Once::new();
    TRIED.call_once(|| {
        std::thread::spawn(move || fetch_if_it_runs_here(pack));
    });
}

fn fetch_if_it_runs_here(pack: &'static CudaPack) {
    if let Err(why) = crate::cuda_check::runs_here() {
        log::info!("No CUDA engine for this computer: {why}; staying on Vulkan");
        return;
    }
    match fetch(pack) {
        Ok(()) => log::info!("CUDA engine ready in {}; used from the next start", pack.dir().display()),
        Err(e) => log::warn!("CUDA engine download failed ({e:#}); staying on Vulkan"),
    }
}

/// On an allowlisted AMD RDNA 2/3/3.5/4 or Snapdragon X ARM64 machine, fetch the
/// matching hosted hardware pack once in the background (when configured), verified
/// by exact SHA-256 and byte length before atomic staging into `models/engines/`.
pub fn fetch_vendor_pack_in_background() {
    if !cfg!(feature = "dynamic-backends") {
        return;
    }
    if crate::hardware::amd_adapter_present() {
        if let Some(pack) = HIP_PACK.as_ref() {
            if !pack.installed() && !crate::hip_check::pack_keeps_failing() {
                static TRIED_HIP: std::sync::Once = std::sync::Once::new();
                TRIED_HIP.call_once(|| {
                    std::thread::spawn(move || {
                        if let Err(why) = crate::hip_check::runs_here() {
                            log::info!("No AMD HIP pack for this computer: {why}; staying on Vulkan");
                            return;
                        }
                        match fetch_vendor_pack(pack) {
                            Ok(()) => log::info!(
                                "{} engine ready in {}; used from the next start",
                                pack.label,
                                pack.dir().display()
                            ),
                            Err(e) => log::warn!("{} engine download failed ({e:#}); staying on Vulkan", pack.label),
                        }
                    });
                });
            }
        }
    }
    if crate::hardware::snapdragon_adreno_adapter_present() {
        if let Some(pack) = OPENCL_ADRENO_PACK.as_ref() {
            if !pack.installed() {
                static TRIED_OCL: std::sync::Once = std::sync::Once::new();
                TRIED_OCL.call_once(|| {
                    std::thread::spawn(move || match fetch_vendor_pack(pack) {
                        Ok(()) => log::info!(
                            "{} engine ready in {}; used from the next start",
                            pack.label,
                            pack.dir().display()
                        ),
                        Err(e) => log::warn!("{} engine download failed ({e:#}); staying on Vulkan/CPU", pack.label),
                    });
                });
            }
        }
    }
}

fn fetch_vendor_pack(pack: &VendorPack) -> anyhow::Result<()> {
    use anyhow::Context;

    if crate::first_run::engine_disk_free().is_some_and(|free| free < pack.bytes * DISK_FOR_PACK) {
        anyhow::bail!("not enough free disk space");
    }
    let engines = pack.dir().parent().context("engines folder")?.to_path_buf();
    std::fs::create_dir_all(&engines)?;
    let zip_path = engines.join(format!("{}.zip.part", pack.folder));
    let staging = engines.join(format!("{}.part", pack.folder));
    let _ = std::fs::remove_dir_all(&staging);
    let result = download_and_unpack_pack(
        pack.label,
        &pack.url(),
        pack.bytes,
        pack.sha256,
        pack.lib_name,
        &pack.dir(),
        &zip_path,
        &staging,
    );
    let _ = std::fs::remove_file(&zip_path);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

/// The zip, the unpacked files (about twice its size) and some air.
const DISK_FOR_PACK: u64 = 4;

fn fetch(pack: &CudaPack) -> anyhow::Result<()> {
    use anyhow::Context;

    if crate::first_run::engine_disk_free().is_some_and(|free| free < pack.bytes * DISK_FOR_PACK) {
        anyhow::bail!("not enough free disk space");
    }
    let engines = pack.dir().parent().context("engines folder")?.to_path_buf();
    std::fs::create_dir_all(&engines)?;
    let zip_path = engines.join(format!("{}.zip.part", pack.folder));
    let staging = engines.join(format!("{}.part", pack.folder));
    let _ = std::fs::remove_dir_all(&staging);
    let result = download_and_unpack_pack(
        "CUDA",
        &pack.url(),
        pack.bytes,
        pack.sha256,
        CUDA_LIB_NAME,
        &pack.dir(),
        &zip_path,
        &staging,
    );
    let _ = std::fs::remove_file(&zip_path);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn download_and_unpack_pack(
    label: &str,
    url: &str,
    expected_bytes: u64,
    expected_sha256: &str,
    entry_lib_name: &str,
    final_dir: &std::path::Path,
    zip_path: &std::path::Path,
    staging: &std::path::Path,
) -> anyhow::Result<()> {
    use anyhow::bail;
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};

    log::info!("Downloading the {label} engine ({:.0} MB)", expected_bytes as f64 / 1e6);
    let mut response = reqwest::blocking::Client::builder()
        .timeout(None::<std::time::Duration>)
        .build()?
        .get(url)
        .send()?
        .error_for_status()?;
    let mut file = std::fs::File::create(zip_path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        total += n as u64;
    }
    drop(file);
    let digest = format!("{:x}", hasher.finalize());
    if total != expected_bytes || !digest.eq_ignore_ascii_case(expected_sha256) {
        bail!("got {total} bytes with SHA-256 {digest}, expected {expected_bytes} bytes and {expected_sha256}");
    }

    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip_path)?)?;
    std::fs::create_dir_all(staging)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        // Flat pack: file names only, never a path that could climb out.
        let Some(name) = entry.enclosed_name().and_then(|p| p.file_name().map(PathBuf::from)) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let mut out = std::fs::File::create(staging.join(name))?;
        std::io::copy(&mut entry, &mut out)?;
    }
    if !staging.join(entry_lib_name).is_file() {
        bail!("the pack has no {entry_lib_name}");
    }
    let _ = std::fs::remove_dir_all(final_dir);
    std::fs::rename(staging, final_dir)?;
    Ok(())
}

/// What every pack's folder name holds, before the version it was built for.
const PACK_NAME: &str = "-llama-cpp-sys-2-";

/// Packs of other versions, about 1 GB each, are of no use to this one: delete them, with the notes and half
/// downloads beside them. One that another running GreenCube has loaded stays until a later start.
#[cfg_attr(not(feature = "dynamic-backends"), allow(dead_code))]
fn remove_other_packs(current: &CudaPack) {
    if let Some(engines) = current.dir().parent() {
        remove_other_packs_in(engines, current.folder);
    }
}

fn remove_other_packs_in(engines: &std::path::Path, current: &str) {
    let Ok(entries) = std::fs::read_dir(engines) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_a_pack = name.starts_with("cuda") && name.contains(PACK_NAME);
        let is_current = name.strip_prefix(current).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
        // A link is never followed: only what the app itself put here goes.
        let Ok(kind) = entry.file_type() else { continue };
        if !is_a_pack || is_current || kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        let removed = if kind.is_dir() { remove_pack(&path) } else { std::fs::remove_file(&path) };
        match removed {
            Ok(()) => log::info!("Removed {name}, left by another version"),
            Err(e) => log::info!("{name}, left by another version, stays for now: {e}"),
        }
    }
}

/// The engine's own library goes first. Windows keeps it while a program has it loaded, and then nothing else is
/// touched; without it, the version it belongs to sees that the pack is gone and does not load half of one.
fn remove_pack(dir: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(dir.join(CUDA_LIB_NAME)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => std::fs::remove_dir_all(dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engines_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gc-engines-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put_pack(engines: &std::path::Path, folder: &str) {
        std::fs::create_dir_all(engines.join(folder)).unwrap();
        for file in [CUDA_LIB_NAME, "cudart.dll"] {
            std::fs::write(engines.join(folder).join(file), b"x").unwrap();
        }
    }

    #[test]
    fn only_the_packs_of_other_versions_are_removed() {
        let engines = engines_folder("others");
        let current = "cuda12-llama-cpp-sys-2-2.0.0-b2";
        for folder in [current, "cuda12-llama-cpp-sys-2-2.0.0-b20", "cuda12-r2-llama-cpp-sys-2-1.0.0", "cuda-notes", "mine"] {
            put_pack(&engines, folder);
        }
        for file in [".starts", ".nofit", ".zip.part"] {
            std::fs::write(engines.join(format!("{current}{file}")), b"x").unwrap();
            std::fs::write(engines.join(format!("cuda12-r2-llama-cpp-sys-2-1.0.0{file}")), b"x").unwrap();
        }
        remove_other_packs_in(&engines, current);
        let mut left: Vec<String> = std::fs::read_dir(&engines).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let mut expected = vec![current.to_string(), "cuda-notes".into(), "mine".into()];
        expected.extend([".starts", ".nofit", ".zip.part"].map(|file| format!("{current}{file}")));
        expected.sort();
        assert_eq!(left, expected);
        assert!(engines.join(current).join(CUDA_LIB_NAME).is_file());
        remove_other_packs_in(&engines.join("not-there"), current);
        let _ = std::fs::remove_dir_all(&engines);
    }

    /// A real library, loaded the way an older GreenCube would have it.
    #[cfg(windows)]
    #[test]
    fn a_pack_in_use_stays_whole() {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::Foundation::FreeLibrary;
        use windows::Win32::System::LibraryLoader::LoadLibraryW;
        let engines = engines_folder("in-use");
        let old = engines.join("cuda12-llama-cpp-sys-2-1.0.0");
        put_pack(&engines, "cuda12-llama-cpp-sys-2-1.0.0");
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("version.dll");
        std::fs::copy(system, old.join(CUDA_LIB_NAME)).unwrap();
        let wide = HSTRING::from(old.join(CUDA_LIB_NAME).as_os_str());
        // SAFETY: a system library copied under another name; `wide` outlives the call.
        let loaded = unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }.unwrap();
        remove_other_packs_in(&engines, "cuda12-llama-cpp-sys-2-2.0.0");
        assert!(old.join(CUDA_LIB_NAME).is_file() && old.join("cudart.dll").is_file());
        // SAFETY: loaded just above, and nothing from it is used.
        unsafe { FreeLibrary(loaded) }.unwrap();
        remove_other_packs_in(&engines, "cuda12-llama-cpp-sys-2-2.0.0");
        assert!(!old.exists());
        let _ = std::fs::remove_dir_all(&engines);
    }

    #[test]
    fn the_cuda_pack_is_built_for_this_llama_cpp() {
        let Some(pack) = CUDA_PACK.as_ref() else { return };
        let lock = include_str!("../Cargo.lock").replace("\r\n", "\n");
        let version = lock
            .split_once("name = \"llama-cpp-sys-2\"\nversion = \"")
            .and_then(|(_, rest)| rest.split('"').next())
            .expect("llama-cpp-sys-2 in Cargo.lock");
        assert!(pack.folder.ends_with(&format!("llama-cpp-sys-2-{version}")), "{} was built for another llama-cpp-sys-2 than {version}", pack.folder);
        assert_eq!(pack.sha256.len(), 64);
    }

    #[test]
    fn hip_and_opencl_pack_folders_match_this_llama_cpp_and_labels_are_distinct() {
        let lock = include_str!("../Cargo.lock").replace("\r\n", "\n");
        let version = lock
            .split_once("name = \"llama-cpp-sys-2\"\nversion = \"")
            .and_then(|(_, rest)| rest.split('"').next())
            .expect("llama-cpp-sys-2 in Cargo.lock");
        assert!(HIP_PACK_FOLDER.ends_with(&format!("llama-cpp-sys-2-{version}")));
        assert!(OPENCL_ADRENO_PACK_FOLDER.ends_with(&format!("llama-cpp-sys-2-{version}")));
        assert_eq!(GpuEngine::Cuda.label(), "CUDA");
        assert_eq!(GpuEngine::Hip.label(), "HIP");
        assert_eq!(GpuEngine::OpenCl.label(), "OpenCL");
        assert_eq!(GpuEngine::Vulkan.label(), "Vulkan");
    }
}
