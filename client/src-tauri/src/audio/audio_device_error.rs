/// Why an audio device or stream could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum AudioDeviceError {
    #[error("Could not initialize {host} Audio Host for this platform.")]
    HostUnavailable { host: String },

    #[error("No available CPAL hosts for this platform.")]
    NoHosts,

    #[error("InputStream is not initialized with a device! Unable to start stream")]
    InputNotInitialized,

    #[error("Output Stream is not initialized with a device! Unable to start stream")]
    OutputNotInitialized,

    #[error("Output device is missing a usable stream config")]
    MissingStreamConfig,

    #[error("Couldn't retrieve native cpal device for {store_key} {display_name}.")]
    NativeDeviceMissing {
        store_key: String,
        display_name: String,
    },

    #[error("Couldn't retrieve native cpal device for {display_name}")]
    SpeakerTestDeviceMissing { display_name: String },

    #[error("Output device {display_name} reports no channels")]
    NoChannels { display_name: String },

    #[error("Output device {display_name} reports no sample rate")]
    NoSampleRate { display_name: String },

    #[error("fake sink channels must be non-zero")]
    FakeSinkChannels,

    #[error("fake sink sample_rate must be non-zero")]
    FakeSinkSampleRate,

    #[error(
        "Playback stream cannot start without a player name set. Hint: .metadata('current_player', String) first."
    )]
    NoCurrentPlayer,

    #[error("{store_key} audio stream is already running!")]
    AlreadyRunning { store_key: String },

    #[error("output streams cannot be metered")]
    OutputNotMeterable,

    #[error("{0}")]
    EncoderInit(String),

    #[error("Failed to access store: {0}")]
    StoreAccess(String),

    #[error("Cannot start input stream without current_player set in store")]
    MissingCurrentPlayer,

    #[error("Failed to create resampler: {0}")]
    ResamplerInit(String),

    #[error("Failed to start input stream: {0:?}")]
    InputStart(rodio::cpal::Error),

    #[error("Failed to build input stream: {0:?}")]
    InputBuild(rodio::cpal::Error),

    #[error("Permission check failed: {0}")]
    PermissionCheck(tauri_plugin_audio_permissions::Error),

    #[error("Audio permission not granted")]
    PermissionDenied,

    #[error("No default input device found. Check your system sound settings.")]
    NoDefaultInput,

    #[error("No default output device found. Check your system sound settings.")]
    NoDefaultOutput,

    #[error("Failed to get input configs: {0}")]
    InputConfigs(rodio::cpal::Error),

    #[error("Failed to get output configs: {0}")]
    OutputConfigs(rodio::cpal::Error),

    /// The dashboard routes on the leading code.
    #[error(
        "INCOMPATIBLE_DEVICE: '{display_name}' has no compatible audio configurations (requires 48kHz or 44.1kHz)"
    )]
    Incompatible { display_name: String },

    #[error("Unknown audio host")]
    UnknownHost,

    #[error(transparent)]
    Sink(#[from] rodio::DeviceSinkError),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}
