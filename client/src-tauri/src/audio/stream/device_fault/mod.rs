mod reporter;

pub use reporter::DeviceFaultReporter;

use rodio::cpal::ErrorKind;

/// What a cpal stream error means for the stream that raised it.
///
/// cpal delivers glitches, followed default-device switches and refused real-time priority
/// through the same error callback as a lost device. Only the last needs the stream rebuilt;
/// rebuilding on the others stops a working microphone or speaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceFault {
    /// The device is gone or the stream is no longer valid.
    Rebuild,
    /// A buffer underrun or overrun. Audio glitched; the stream is still running.
    Xrun,
    /// cpal followed the system default to another device; the stream is still running.
    Rerouted,
    /// Real-time scheduling was refused; the stream is still running.
    RealtimeDenied,
}

impl DeviceFault {
    /// Every kind not listed rebuilds, including kinds a later cpal adds.
    pub fn classify(kind: ErrorKind) -> Self {
        match kind {
            ErrorKind::Xrun => Self::Xrun,
            ErrorKind::DeviceChanged => Self::Rerouted,
            ErrorKind::RealtimeDenied => Self::RealtimeDenied,
            _ => Self::Rebuild,
        }
    }

    pub fn requires_rebuild(&self) -> bool {
        matches!(self, Self::Rebuild)
    }

    /// `AVAudioSessionErrorInsufficientPriority` (`!pri`), which cpal passes through as the
    /// number inside a `BackendError` message.
    const IOS_INSUFFICIENT_PRIORITY: &'static str = "561017449";

    /// Whether a stream would not open because a call or another app has the audio.
    pub fn is_held_elsewhere(error: &str) -> bool {
        error.contains(Self::IOS_INSUFFICIENT_PRIORITY)
    }

    /// `RPC_E_CHANGED_MODE`. Windows translates the text of the error, but not the number.
    const WINDOWS_THREAD_MODE: &'static str = "-2147417850";

    /// Whether Windows refused the default device because of the COM mode of one of its own
    /// threads. It then refuses until BVC restarts, but the device still opens by its ID.
    pub fn is_thread_mode_conflict(error: &str) -> bool {
        error.contains(Self::WINDOWS_THREAD_MODE)
    }

    /// Whether a stream build failed because the device refused the requested config, rather
    /// than because the device is gone. WASAPI reports a refused buffer size as `BackendError`
    /// (`E_INVALIDARG`), and a zero channel count, rate or buffer is `InvalidInput`.
    pub fn is_config_rejection(kind: ErrorKind) -> bool {
        matches!(
            kind,
            ErrorKind::UnsupportedConfig | ErrorKind::InvalidInput | ErrorKind::BackendError
        )
    }
}
