//! Whether the CUDA engine can be trusted on this computer: are the card and its
//! driver new enough for the pack, and did the last starts on it end well.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use crate::engine_backends::{gpu_engine, GpuEngine, CUDA_PACK};

/// The oldest card the pack is compiled for (CMAKE_CUDA_ARCHITECTURES in
/// build-cuda-engine.yml): compute capability 6.1, the GTX 10 series.
const OLDEST_CARD: (i32, i32) = (6, 1);

/// The pack is built with CUDA 12.4. A driver from an older 12.x loads it, but
/// cannot compile its code for the cards it carries no ready-made code for
/// (GTX 10, GTX 16 and RTX 20).
const OLDEST_DRIVER: i32 = 12_040;

/// Starts in a row that put an engine on the card and never reached an answer.
/// A crash inside NVIDIA's code takes the whole app with it, so without a limit
/// every next start would pick CUDA and crash again.
const GIVE_UP_AFTER: u32 = 2;

/// Can the pack run here at all? Asked once, from NVIDIA's own driver, before
/// 624 MB are downloaded and before the engine is chosen.
pub fn runs_here() -> Result<(), String> {
    static ANSWER: OnceLock<Result<(), String>> = OnceLock::new();
    ANSWER.get_or_init(|| ask_driver().and_then(|(driver, card)| new_enough(driver, card))).clone()
}

fn new_enough(driver: i32, oldest_card: (i32, i32)) -> Result<(), String> {
    if oldest_card < OLDEST_CARD {
        return Err(format!("an NVIDIA card here is too old for it (compute capability {}.{})", oldest_card.0, oldest_card.1));
    }
    if driver < OLDEST_DRIVER {
        return Err(format!("the NVIDIA driver is too old for it (CUDA {}.{})", driver / 1000, driver % 1000 / 10));
    }
    Ok(())
}

/// The CUDA version the driver knows, and the oldest NVIDIA card it drives.
fn ask_driver() -> Result<(i32, (i32, i32)), String> {
    const MAJOR: i32 = 75; // CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR
    const MINOR: i32 = 76;
    type Init = unsafe extern "system" fn(u32) -> i32;
    type Number = unsafe extern "system" fn(*mut i32) -> i32;
    type Device = unsafe extern "system" fn(*mut i32, i32) -> i32;
    type Attribute = unsafe extern "system" fn(*mut i32, i32, i32) -> i32;

    fn done(code: i32, what: &str) -> Result<(), String> {
        if code == 0 { Ok(()) } else { Err(format!("{what} failed in the NVIDIA driver (error {code})")) }
    }
    let missing = |e: libloading::Error| format!("no NVIDIA driver with CUDA ({e})");

    // SAFETY: the documented signatures of NVIDIA's driver API; every pointer is
    // to a local that outlives its call. The library stays loaded for good: the
    // CUDA engine uses the same one.
    unsafe {
        #[cfg(windows)]
        let library: libloading::Library = {
            use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};
            Library::load_with_flags("nvcuda.dll", LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(missing)?.into()
        };
        #[cfg(not(windows))]
        let library = libloading::Library::new("libcuda.so.1").map_err(missing)?;
        let library: &'static libloading::Library = Box::leak(Box::new(library));

        let init = library.get::<Init>(b"cuInit\0").map_err(missing)?;
        let driver_version = library.get::<Number>(b"cuDriverGetVersion\0").map_err(missing)?;
        let device_count = library.get::<Number>(b"cuDeviceGetCount\0").map_err(missing)?;
        let device = library.get::<Device>(b"cuDeviceGet\0").map_err(missing)?;
        let attribute = library.get::<Attribute>(b"cuDeviceGetAttribute\0").map_err(missing)?;

        done(init(0), "cuInit")?;
        let (mut driver, mut count) = (0, 0);
        done(driver_version(&mut driver), "cuDriverGetVersion")?;
        done(device_count(&mut count), "cuDeviceGetCount")?;
        let mut oldest = None;
        for ordinal in 0..count {
            let (mut handle, mut major, mut minor) = (0, 0, 0);
            done(device(&mut handle, ordinal), "cuDeviceGet")?;
            done(attribute(&mut major, MAJOR, handle), "cuDeviceGetAttribute")?;
            done(attribute(&mut minor, MINOR, handle), "cuDeviceGetAttribute")?;
            oldest = Some(oldest.map_or((major, minor), |card: (i32, i32)| card.min((major, minor))));
        }
        Ok((driver, oldest.ok_or("the NVIDIA driver lists no card")?))
    }
}

/// Set from the moment an engine goes onto the card with CUDA until it answers.
static UNPROVEN: AtomicBool = AtomicBool::new(false);

/// Beside the pack's folder: the app version and how many starts in a row failed.
fn starts_file() -> Option<PathBuf> {
    let pack = CUDA_PACK.as_ref()?;
    Some(pack.dir().parent()?.join(format!("{}.starts", pack.folder)))
}

/// Another app version starts counting again: its engine code may well work.
fn failed_starts(noted: &str, app_version: &str) -> u32 {
    let mut parts = noted.split_whitespace();
    if parts.next() != Some(app_version) {
        return 0;
    }
    parts.next().and_then(|count| count.parse().ok()).unwrap_or(0)
}

fn noted_starts() -> u32 {
    starts_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map_or(0, |noted| failed_starts(&noted, env!("CARGO_PKG_VERSION")))
}

fn note_starts(count: u32) {
    let Some(file) = starts_file() else { return };
    let noted = if count == 0 {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        std::fs::write(&file, format!("{} {count}", env!("CARGO_PKG_VERSION")))
    };
    if let Err(e) = noted {
        log::warn!("Could not note the CUDA start in {}: {e}", file.display());
    }
}

/// Run `load`, which brings in the pack's libraries. A damaged file can crash
/// right there, so this start counts as failed until `load` comes back.
pub fn while_loading<T>(load: impl FnOnce() -> T) -> T {
    let failed_before = noted_starts();
    note_starts(failed_before + 1);
    let loaded = load();
    note_starts(failed_before);
    loaded
}

/// The last starts on CUDA died before an answer: stay on Vulkan.
pub fn keeps_failing() -> bool {
    noted_starts() >= GIVE_UP_AFTER
}

/// Call right before an engine goes onto the graphics card.
pub fn engine_going_on_card() {
    if gpu_engine() != Some(GpuEngine::Cuda) || UNPROVEN.swap(true, Ordering::Relaxed) {
        return;
    }
    note_starts(noted_starts() + 1);
}

/// Call when the engine has answered, and when the app closes normally.
pub fn engine_worked() {
    if UNPROVEN.swap(false, Ordering::Relaxed) {
        note_starts(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_cards_and_old_drivers_stay_on_vulkan() {
        assert!(new_enough(12_040, (6, 1)).is_ok());
        assert!(new_enough(13_000, (12, 0)).is_ok());
        assert!(new_enough(13_000, (5, 2)).unwrap_err().contains("card"));
        assert!(new_enough(12_020, (7, 5)).unwrap_err().contains("driver is too old for it (CUDA 12.2)"));
    }

    #[test]
    fn failed_starts_are_counted_per_app_version() {
        assert_eq!(failed_starts("1.2.3 2", "1.2.3"), 2);
        assert_eq!(failed_starts("1.2.3 2", "1.2.4"), 0);
        assert_eq!(failed_starts("", "1.2.3"), 0);
        assert_eq!(failed_starts("1.2.3 many", "1.2.3"), 0);
    }
}
