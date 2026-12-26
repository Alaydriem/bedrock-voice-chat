use super::AudioDeviceError;
use serde::{Serialize, Serializer};

/// Why an audio command was refused.
///
/// Reaches the webview as its text. The dashboard routes on the `NO_INPUT_DEVICE`,
/// `NO_OUTPUT_DEVICE` and `INCOMPATIBLE_DEVICE` codes, and on the system error inside them.
#[derive(Debug, thiserror::Error)]
pub enum AudioCommandError {
    #[error(transparent)]
    Device(#[from] AudioDeviceError),

    /// Prints the whole chain: the system error code is in the innermost cause.
    #[error("NO_INPUT_DEVICE: {0:#}")]
    NoInputDevice(anyhow::Error),

    /// Prints the whole chain, for the same reason as `NoInputDevice`.
    #[error("NO_OUTPUT_DEVICE: {0:#}")]
    NoOutputDevice(anyhow::Error),

    #[error("Failed to read the audio stream state: {0:#}")]
    StreamState(anyhow::Error),

    #[error("Failed to restart audio stream: {0:?}")]
    Restart(anyhow::Error),

    #[error("No current player set for recording")]
    NoRecordingPlayer,

    #[error("Recording started but no session ID available")]
    NoRecordingSession,

    #[error("Failed to start recording: {0:?}")]
    StartRecording(anyhow::Error),

    #[error("Failed to stop recording: {0:?}")]
    StopRecording(anyhow::Error),

    #[error("Failed to start input meter: {0:?}")]
    StartInputMeter(anyhow::Error),

    #[error("Failed to stop input meter: {0:?}")]
    StopInputMeter(anyhow::Error),

    #[error("Speaker test task failed: {0:?}")]
    SpeakerTestTask(tokio::task::JoinError),

    #[error("Could not play through that device: {0:?}")]
    SpeakerTest(anyhow::Error),

    /// A jukebox or whisper setting that could not be applied.
    #[error("{0}")]
    Setting(anyhow::Error),
}

impl Serialize for AudioCommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}
