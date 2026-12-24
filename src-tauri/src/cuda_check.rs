//! Whether the CUDA engine can be trusted on this computer: are the card and its
//! driver new enough for the pack, and did the last starts on it end well. And
//! whether it is the faster one for the model in use: only when all of it fits
//! on the card.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::engine_backends::{gpu_engine, GpuEngine, CUDA_PACK};

/// The oldest card the pack is compiled for (CMAKE_CUDA_ARCHITECTURES in
/// build-cuda-engine.yml): compute capability 6.1, the GTX 10 series.
const OLDEST_CARD: (i32, i32) = (6, 1);

/// The pack is built with CUDA 12.8 (build-cuda-engine.yml): the same engine
/// built with 12.4 read long documents 1.3-1.7x slower. Its cuBLAS and the
/// code it carries as PTX (for cards between and after the ones it has ready
/// code for) need a driver that knows 12.8; an older one keeps Vulkan.
const OLDEST_DRIVER: i32 = 12_080;

/// Starts in a row that put an engine on the card and crashed or failed there
/// before an answer. A crash inside NVIDIA's code takes the whole app with it, so
/// without a limit every next start would pick CUDA and crash again.
const GIVE_UP_AFTER: u32 = 2;

/// Can the pack run here at all? Asked once, from NVIDIA's own driver, before
/// the pack is downloaded and before the engine is chosen.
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

/// How CUDA is doing since the app started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// Nothing on the card yet, or it has answered.
    Settled,
    /// An engine went onto the card and has not answered. Already counted as a
    /// failed start, because a crash leaves no time to count it.
    Trying,
    /// It gave an error instead of an answer.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    GoingOnCard,
    Worked,
    Failed,
    AppClosing,
}

impl Start {
    /// The next state, and the number of failed starts to note when it changes.
    fn after(self, event: Event, noted: impl Fn() -> u32) -> (Self, Option<u32>) {
        match (self, event) {
            (Self::Settled, Event::GoingOnCard) => (Self::Trying, Some(noted() + 1)),
            (Self::Trying, Event::Failed) => (Self::Failed, None),
            (Self::Trying | Self::Failed, Event::Worked) => (Self::Settled, Some(0)),
            // Closed before the first answer: says nothing, so this start does not count.
            (Self::Trying, Event::AppClosing) => (Self::Settled, Some(noted().saturating_sub(1))),
            (same, _) => (same, None),
        }
    }
}

static START: Mutex<Start> = Mutex::new(Start::Settled);

fn happened(event: Event) {
    let Ok(mut start) = START.lock() else { return };
    let (next, count) = start.after(event, noted_starts);
    *start = next;
    if let Some(count) = count {
        note_starts(count);
    }
}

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

/// The last starts on CUDA crashed or failed before an answer: stay on Vulkan.
pub fn keeps_failing() -> bool {
    noted_starts() >= GIVE_UP_AFTER
}

/// Call right before an engine goes onto the graphics card.
pub fn engine_going_on_card() {
    if gpu_engine() == Some(GpuEngine::Cuda) {
        happened(Event::GoingOnCard);
    }
}

/// Call when an engine has answered. An answer from the processor proves nothing
/// about the card.
pub fn engine_worked() {
    if !crate::inference::is_processor_only_context() {
        happened(Event::Worked);
    }
}

/// Call when the card gave an error where the processor would have worked.
pub fn engine_failed() {
    happened(Event::Failed);
}

/// Call when the app closes normally.
pub fn app_closing() {
    happened(Event::AppClosing);
}

/// A model with layers left out of the card, and the engine that tried.
type DoesNotFit = (String, GpuEngine);

/// What to note once `model` is loaded. Measured on a T4 with 3.4 to 11 GB free
/// (24 Dec 2026): with every layer on the card CUDA writes 8-34% faster than Vulkan,
/// and 6-32% faster when only experts stay in memory. With some layers left out it
/// was 16-36% slower on a small card, because CUDA keeps more of the card for itself
/// and fewer layers fit (slower on a GTX 1650 too); that cost shrinks on a bigger
/// card, but Vulkan is never worse there than what people had. A model CUDA could
/// not fit stays noted when Vulkan then fits it, or the two would take turns at
/// every start.
fn after_loading(noted: Option<DoesNotFit>, model: &str, engine: GpuEngine, fits: bool) -> Option<DoesNotFit> {
    let cuda_could_not = engine == GpuEngine::Vulkan && noted.as_ref().is_some_and(|(name, by)| name == model && *by == GpuEngine::Cuda);
    if cuda_could_not {
        noted
    } else if fits {
        None
    } else {
        Some((model.to_string(), engine))
    }
}

/// Beside the pack's folder: the app version, the engine and the model.
fn does_not_fit_file() -> Option<PathBuf> {
    CUDA_PACK.as_ref().map(|pack| pack.dir().with_file_name(format!("{}.nofit", pack.folder)))
}

/// Another app version looks again: its engine may need less of the card.
fn read_does_not_fit(noted: &str, app_version: &str) -> Option<DoesNotFit> {
    let mut parts = noted.trim().splitn(3, ' ');
    if parts.next() != Some(app_version) {
        return None;
    }
    let engine = [GpuEngine::Cuda, GpuEngine::Vulkan].into_iter().find(|engine| parts.clone().next() == Some(engine.label()))?;
    parts.nth(1).map(|model| (model.to_string(), engine))
}

/// The model last used here, when it did not fit on the card: Vulkan is the faster one.
pub fn does_not_fit() -> Option<String> {
    let noted = std::fs::read_to_string(does_not_fit_file()?).ok()?;
    read_does_not_fit(&noted, env!("CARGO_PKG_VERSION")).map(|(model, _)| model)
}

/// Call when the chat's model is on the graphics card, or found no room there.
/// Decides the engine for the next start, and fetches CUDA where it will be the
/// faster one.
pub fn model_loaded(path: &str) {
    if !cfg!(feature = "dynamic-backends") || !crate::hardware::nvidia_adapter_present() {
        return;
    }
    let (Some(engine), Some(file), Some(model)) = (gpu_engine(), does_not_fit_file(), std::path::Path::new(path).file_name()) else { return };
    use crate::runtime::{is_partial_gpu_offload, no_room_on_card};
    let fits = !no_room_on_card() && !is_partial_gpu_offload();
    let before = std::fs::read_to_string(&file).ok().and_then(|noted| read_does_not_fit(&noted, env!("CARGO_PKG_VERSION")));
    let now = after_loading(before.clone(), &model.to_string_lossy(), engine, fits);
    if now != before {
        let noted = match &now {
            Some((model, engine)) => {
                log::info!("Not every layer of {model} fits on the card: Vulkan from the next start");
                file.parent().map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::write(&file, format!("{} {} {model}", env!("CARGO_PKG_VERSION"), engine.label())))
            }
            None => std::fs::remove_file(&file),
        };
        if let Err(e) = noted {
            log::warn!("Could not note which engine suits this model in {}: {e}", file.display());
        }
    }
    if now.is_none() {
        crate::engine_backends::fetch_cuda_engine_in_background();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_cards_and_old_drivers_stay_on_vulkan() {
        assert!(new_enough(12_080, (6, 1)).is_ok());
        assert!(new_enough(12_040, (8, 6)).unwrap_err().contains("driver is too old for it (CUDA 12.4)"));
        assert!(new_enough(13_000, (12, 0)).is_ok());
        assert!(new_enough(13_000, (5, 2)).unwrap_err().contains("card"));
        assert!(new_enough(12_020, (7, 5)).unwrap_err().contains("driver is too old for it (CUDA 12.2)"));
    }

    /// The failed starts noted after one start of the app with these events.
    fn noted_after(before: u32, events: &[Event]) -> u32 {
        let (mut start, mut noted) = (Start::Settled, before);
        for &event in events {
            let (next, count) = start.after(event, || noted);
            start = next;
            noted = count.unwrap_or(noted);
        }
        noted
    }

    #[test]
    fn a_start_counts_as_failed_until_the_card_answers() {
        use Event::*;
        assert_eq!(noted_after(0, &[GoingOnCard]), 1, "a crash");
        assert_eq!(noted_after(1, &[GoingOnCard, Failed, AppClosing]), 2, "an error, then closed normally");
        assert_eq!(noted_after(1, &[GoingOnCard, Failed, GoingOnCard, Failed]), 2, "one start counts once");
        assert_eq!(noted_after(1, &[GoingOnCard, AppClosing]), 1, "closed before an answer");
        assert_eq!(noted_after(1, &[GoingOnCard, Worked, AppClosing]), 0);
        assert_eq!(noted_after(1, &[GoingOnCard, Failed, GoingOnCard, Worked]), 0, "worked at the second try");
        assert_eq!(noted_after(0, &[GoingOnCard, Worked, Failed, AppClosing]), 0, "an error after it had proved itself");
        assert_eq!(noted_after(0, &[Failed, AppClosing]), 0, "never on the card");
    }

    #[test]
    fn cuda_only_for_a_model_that_fits_on_the_card() {
        use GpuEngine::{Cuda, Vulkan};
        let noted = |model: &str, engine| Some((model.to_string(), engine));
        assert_eq!(after_loading(None, "small", Vulkan, true), None);
        assert_eq!(after_loading(None, "small", Cuda, true), None);
        assert_eq!(after_loading(None, "big", Vulkan, false), noted("big", Vulkan));
        assert_eq!(after_loading(None, "big", Cuda, false), noted("big", Cuda));
        assert_eq!(after_loading(noted("big", Cuda), "small", Vulkan, true), None, "another model, looked at afresh");
        assert_eq!(after_loading(noted("big", Vulkan), "big", Vulkan, true), None, "a game had the card's memory last time");
        // Vulkan fits what CUDA could not: stay there instead of taking turns.
        assert_eq!(after_loading(noted("big", Cuda), "big", Vulkan, true), noted("big", Cuda));
        assert_eq!(after_loading(noted("big", Cuda), "big", Vulkan, false), noted("big", Cuda));
    }

    #[test]
    fn a_model_that_did_not_fit_is_read_back() {
        assert_eq!(read_does_not_fit("1.2.3 CUDA my own model.gguf", "1.2.3"), Some(("my own model.gguf".into(), GpuEngine::Cuda)));
        assert_eq!(read_does_not_fit("1.2.3 Vulkan a.gguf\n", "1.2.3"), Some(("a.gguf".into(), GpuEngine::Vulkan)));
        assert_eq!(read_does_not_fit("1.2.3 CUDA a.gguf", "1.2.4"), None);
        assert_eq!(read_does_not_fit("1.2.3 CUDA", "1.2.3"), None);
        assert_eq!(read_does_not_fit("", "1.2.3"), None);
    }

    #[test]
    fn failed_starts_are_counted_per_app_version() {
        assert_eq!(failed_starts("1.2.3 2", "1.2.3"), 2);
        assert_eq!(failed_starts("1.2.3 2", "1.2.4"), 0);
        assert_eq!(failed_starts("", "1.2.3"), 0);
        assert_eq!(failed_starts("1.2.3 many", "1.2.3"), 0);
    }
}
