/// Why a track could not be written as a BWav file.
#[derive(Debug, thiserror::Error)]
pub enum BwavRenderError {
    #[error("No audio data found for the track")]
    NoAudio,
}
