use rodio::cpal::{BufferSize, SampleFormat, StreamConfig};

// Resolved capture parameters shared by every input source variant. The gate,
// resampler, and InputProcessCore are built from these regardless of whether the
// samples originate from a live cpal device or the test bridge, so the input
// path sees one uniform configuration.
pub(crate) struct CaptureConfig {
    pub stream: StreamConfig,
    pub sample_format: SampleFormat,
}

impl CaptureConfig {
    /// The buffer size a capture stream asks for first.
    ///
    /// Mobile audio backends (CoreAudio on iOS, AAudio on Android) get the default, otherwise
    /// the input stream may fail to initialize or produce no audio. Desktop asks for one 20 ms
    /// frame.
    pub(crate) fn preferred_buffer_size() -> BufferSize {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        return BufferSize::Default;

        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        return BufferSize::Fixed(crate::audio::BUFFER_SIZE);
    }
}
