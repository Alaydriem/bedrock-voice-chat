use std::io::Write;
use std::path::Path;

use tauri_plugin_curia::curia;

/// One step that moves a file from its first path to its second, replacing what is there.
pub type MoveStep = fn(&Path, &Path) -> std::io::Result<()>;

/// Replaces and moves files in the app data folders.
///
/// A packaged (MSIX) build sees one app data folder backed by two places: files that existed
/// before the package resolve to the real folder, new files go to the package's private copy.
/// A rename from one onto the other fails with `ERROR_NOT_SAME_DEVICE`. The plain rename is
/// always tried first, so the atomic replace still applies wherever it works.
pub struct FileReplacer {
    rename: MoveStep,
    copying_move: MoveStep,
}

impl FileReplacer {
    #[cfg(windows)]
    const ERROR_NOT_SAME_DEVICE: i32 = 17;

    #[cfg(windows)]
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    #[cfg(windows)]
    const MOVEFILE_COPY_ALLOWED: u32 = 0x2;
    #[cfg(windows)]
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    pub fn new(rename: MoveStep, copying_move: MoveStep) -> Self {
        Self {
            rename,
            copying_move,
        }
    }

    pub fn system() -> Self {
        Self::new(|from, to| std::fs::rename(from, to), Self::copying_move)
    }

    /// Moves `from` onto `to`, copying the bytes when the two are on different volumes.
    #[cfg(windows)]
    pub fn copying_move(from: &Path, to: &Path) -> std::io::Result<()> {
        use std::os::windows::ffi::OsStrExt;

        windows_targets::link!("kernel32.dll" "system" fn MoveFileExW(
            lpexistingfilename: *const u16,
            lpnewfilename: *const u16,
            dwflags: u32,
        ) -> i32);

        let wide = |path: &Path| -> Vec<u16> {
            path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
        };
        let from = wide(from);
        let to = wide(to);
        let flags = Self::MOVEFILE_REPLACE_EXISTING
            | Self::MOVEFILE_COPY_ALLOWED
            | Self::MOVEFILE_WRITE_THROUGH;

        // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call.
        let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) };
        if moved == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    /// Moves `from` onto `to`, copying the bytes when the two are on different volumes.
    #[cfg(not(windows))]
    pub fn copying_move(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::rename(from, to)
    }

    /// Replaces `path` with `contents` through `temporary`. On every exit `temporary` is gone.
    pub fn replace(&self, temporary: &Path, path: &Path, contents: &[u8]) -> std::io::Result<()> {
        let replaced = Self::write_file(temporary, contents)
            .and_then(|()| self.place(temporary, path, contents));
        let _ = std::fs::remove_file(temporary);
        replaced
    }

    /// Moves `from` onto `to`, replacing what is there.
    pub fn move_file(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        match (self.rename)(from, to) {
            Err(e) if Self::crosses_volumes(&e) => {
                Self::report_crossing(&e);
                (self.copying_move)(from, to)
            }
            result => result,
        }
    }

    // The in-place write follows any failure of the copying move, but only once the rename
    // has shown the two paths are on different volumes.
    fn place(&self, temporary: &Path, path: &Path, contents: &[u8]) -> std::io::Result<()> {
        match (self.rename)(temporary, path) {
            Err(e) if Self::crosses_volumes(&e) => {
                Self::report_crossing(&e);
                (self.copying_move)(temporary, path).or_else(|e| {
                    curia::warn!("a copying move failed, writing the file in place", {
                        error: e.to_string(),
                    });
                    Self::write_file(path, contents)
                })
            }
            result => result,
        }
    }

    fn report_crossing(error: &std::io::Error) {
        curia::warn!("a rename crossed volumes, retrying as a copying move", {
            error: error.to_string(),
        });
    }

    #[cfg(windows)]
    fn crosses_volumes(error: &std::io::Error) -> bool {
        error.raw_os_error() == Some(Self::ERROR_NOT_SAME_DEVICE)
    }

    #[cfg(not(windows))]
    fn crosses_volumes(_error: &std::io::Error) -> bool {
        false
    }

    fn write_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
        let mut file = std::fs::File::create(path)?;
        file.write_all(contents)?;
        file.flush()?;
        file.sync_all()
    }
}
