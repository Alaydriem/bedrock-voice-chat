/// How this copy of the client was installed on Windows, as Windows reports it.
///
/// Decided by package identity rather than by install path: a package registered from a
/// folder (Developer Mode) does not run from `WindowsApps`, but it is still packaged and still
/// gets MSIX file-system virtualization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallSource {
    /// A Microsoft Store (MSIX) package.
    Msix,
    /// The direct-download installer, or any other unpackaged run.
    Nsis,
}

impl InstallSource {
    const STATUS_SUCCESS: i32 = 0;
    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
    const APPMODEL_ERROR_NO_PACKAGE: i32 = 15700;

    /// `None` off Windows, and when Windows answers with a status this does not expect.
    pub fn current() -> Option<Self> {
        #[cfg(windows)]
        {
            windows_targets::link!("kernel32.dll" "system" fn GetCurrentPackageFullName(
                packagefullnamelength: *mut u32,
                packagefullname: *mut u16,
            ) -> i32);

            let mut length = 0u32;
            // SAFETY: a zero length with a null buffer asks only for the status and the
            // required length; nothing is written through the null pointer.
            let status = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
            Self::from_package_status(status)
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    /// Maps a `GetCurrentPackageFullName` status to an install source.
    pub fn from_package_status(status: i32) -> Option<Self> {
        match status {
            Self::APPMODEL_ERROR_NO_PACKAGE => Some(Self::Nsis),
            Self::STATUS_SUCCESS | Self::ERROR_INSUFFICIENT_BUFFER => Some(Self::Msix),
            _ => None,
        }
    }

    /// The value of the `install` Sentry tag.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Msix => "msix",
            Self::Nsis => "nsis",
        }
    }
}
