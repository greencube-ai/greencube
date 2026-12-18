//! Background programs start without a window.
//!
//! On Windows every console program GreenCube starts — git for Code's undo
//! points, the hardware checks at launch, `cmd /C start` for opening a page —
//! flashes a black window unless it is told not to. Code saves an undo point
//! around every step, so a build filled the screen with windows opening and
//! closing (Hector, 2026-09-27). Programs that are MEANT to be seen (a
//! PowerShell window someone asked for) are opened by `start`, which gives
//! them their own window regardless; only the helper in between is hidden.

pub(crate) trait NoConsoleWindow {
    /// No console window for this program (Windows); nothing elsewhere.
    fn no_console_window(&mut self) -> &mut Self;
}

impl NoConsoleWindow for std::process::Command {
    fn no_console_window(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            self.creation_flags(CREATE_NO_WINDOW);
        }
        self
    }
}
