//! Single-frame screen capture via the Windows.Graphics.Capture API.
//!
//! The underlying `windows-capture` crate exposes a streaming API: you register
//! a handler, frames arrive on a background thread, and you call
//! `control.stop()` when you've had enough. For Phase 1 we just want one PNG
//! on disk, so this module wraps that loop and returns after the first frame.
//!
//! Tauri command worker threads tend to have COM pre-initialized as STA by
//! the time we run, so calling `Session::start(...)` directly fails with
//! `FailedToInitWinRT` (RoInitialize(MULTITHREADED) returns RPC_E_CHANGED_MODE
//! when the apartment is already STA). We use `start_free_threaded(...)`
//! instead, which spawns a fresh `std::thread::spawn` with no prior COM
//! apartment, runs the message loop there, and gives us a `CaptureControl`
//! to wait on. Each call gets its own short-lived thread. That's fine for
//! Phase 1's throwaway button. Phase 3's agent loop should reuse one
//! long-lived capture thread to avoid the per-call init overhead.

use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use windows_capture::{
    capture::{Context as CaptureContext, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
};

struct CapturedFrame {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

struct Session {
    // Wrapped in Option so we only deliver once; later frames are ignored
    // until the capture actually stops.
    sender: Option<SyncSender<CapturedFrame>>,
}

impl GraphicsCaptureApiHandler for Session {
    type Flags = SyncSender<CapturedFrame>;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(ctx: CaptureContext<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self {
            sender: Some(ctx.flags),
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if let Some(sender) = self.sender.take() {
            let mut buffer = frame.buffer()?;
            let width = buffer.width();
            let height = buffer.height();
            let bgra = buffer.as_raw_buffer().to_vec();
            let _ = sender.send(CapturedFrame {
                width,
                height,
                bgra,
            });
        }
        control.stop();
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Capture one frame of the primary monitor and save it as a PNG under
/// `%TEMP%\greencube\screenshots\<unix_ms>.png`. Returns the absolute path.
pub fn capture_primary_to_png() -> Result<PathBuf> {
    let monitor = Monitor::primary().context("No primary monitor available")?;

    let (tx, rx) = sync_channel::<CapturedFrame>(1);
    let settings = Settings::new(
        monitor,
        CursorCaptureSettings::WithCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        tx,
    );

    // `start_free_threaded` spawns its own thread that does WinRT init and
    // runs the capture message loop. It returns immediately with a
    // CaptureControl we can wait on.
    let control = Session::start_free_threaded(settings).map_err(|e| {
        // Crate flattens the underlying HRESULT into an enum variant — log the
        // Debug form so we get the variant name and any nested error chain.
        log::error!("windows-capture start_free_threaded failed: {e:?}");
        anyhow!("Capture session failed: {e:?}")
    })?;

    // Block until the handler ships us a frame (and calls `control.stop()` on
    // the per-frame InternalCaptureControl, which winds down the message loop).
    let frame = rx
        .recv_timeout(Duration::from_secs(5))
        .context("Capture stopped without producing a frame")?;

    // Wait for the spawned capture thread to fully exit so we don't race its
    // shutdown when the next call comes in.
    if let Err(e) = control.wait() {
        log::warn!("Capture thread exited with error: {e:?}");
    }

    let pixels = bgra_to_rgba_unpadded(&frame.bgra, frame.width, frame.height)?;

    let dir = std::env::temp_dir().join("greencube").join("screenshots");
    std::fs::create_dir_all(&dir).context("Failed to create screenshot directory")?;
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("{ts_ms}.png"));

    write_png_rgba(&path, &pixels, frame.width, frame.height).context("Failed to encode PNG")?;

    Ok(path)
}

/// Swap BGRA -> RGBA and strip any GPU row padding (stride > width * 4) so
/// the result is contiguous `width * height * 4` bytes the PNG encoder wants.
fn bgra_to_rgba_unpadded(bgra: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| anyhow!("Frame dimensions overflow: {width}x{height}"))?;

    if bgra.len() < expected {
        return Err(anyhow!(
            "Capture buffer smaller than expected: got {}, need >= {}",
            bgra.len(),
            expected
        ));
    }

    let row_bytes = w * 4;
    let stride = if h == 0 { row_bytes } else { bgra.len() / h };
    if stride < row_bytes {
        return Err(anyhow!(
            "Capture stride {stride} smaller than row width {row_bytes}"
        ));
    }

    let mut out = Vec::with_capacity(expected);
    for row in 0..h {
        let start = row * stride;
        let row_slice = &bgra[start..start + row_bytes];
        for chunk in row_slice.chunks_exact(4) {
            out.push(chunk[2]); // R <- B
            out.push(chunk[1]); // G
            out.push(chunk[0]); // B <- R
            out.push(chunk[3]); // A
        }
    }
    Ok(out)
}

fn write_png_rgba(path: &std::path::Path, rgba: &[u8], width: u32, height: u32) -> Result<()> {
    let file = std::fs::File::create(path)
        .with_context(|| format!("Failed to create {}", path.display()))?;
    let mut writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(&mut writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder
        .write_header()
        .map_err(|e| anyhow!("PNG header failed: {e}"))?;
    png_writer
        .write_image_data(rgba)
        .map_err(|e| anyhow!("PNG body write failed: {e}"))?;
    Ok(())
}
