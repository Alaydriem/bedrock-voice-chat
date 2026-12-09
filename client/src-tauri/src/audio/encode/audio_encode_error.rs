/// Why an audio file could not be encoded to Ogg Opus.
#[derive(Debug, thiserror::Error)]
pub enum AudioEncodeError {
    #[error("Failed to open file: {0}")]
    OpenFile(#[source] std::io::Error),

    #[error("Failed to decode audio file: {0}")]
    Decode(#[source] rodio::decoder::DecoderError),

    #[error("No audio samples found in file")]
    NoSamples,

    #[error("Failed to create Opus encoder: {0}")]
    EncoderInit(#[source] opus2::Error),

    #[error("Failed to set bitrate: {0}")]
    Bitrate(#[source] opus2::Error),

    #[error("Opus encode error: {0}")]
    Encode(#[source] opus2::Error),

    #[error("Opus encode error on final frame: {0}")]
    EncodeFinalFrame(#[source] opus2::Error),

    #[error("Failed to create resampler: {0}")]
    ResamplerInit(String),

    #[error("Adapter error: {0}")]
    Adapter(String),

    #[error("Resample error: {0}")]
    Resample(String),
}
