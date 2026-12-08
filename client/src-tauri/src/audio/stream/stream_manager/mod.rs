mod audio_sink;
pub(crate) mod device_lease;
#[cfg(feature = "e2e")]
pub(crate) mod frame_clock;
mod input;
mod input_core;
mod input_encoder;
mod input_level_peak;
pub(crate) mod job_set;
pub(crate) mod metadata_store;
mod mono_to_panned;
pub mod output;
mod resampler;
pub(crate) mod sink;
mod sink_manager;
pub(crate) mod source;

use common::structs::audio::{StreamEvent, StreamMetadata};

use crate::audio::{AudioDevice, AudioDeviceError};

pub(crate) use audio_sink::AudioSinkType;
pub(crate) use common::traits::StreamTrait;
pub(crate) use device_lease::DeviceLease;
pub(crate) use input::InputStream;
pub use input_core::InputProcessCore;
pub use input_encoder::InputEncoder;
pub use input_level_peak::InputLevelPeak;
pub(crate) use job_set::JobSet;
pub(crate) use output::OutputStream;
pub use resampler::AudioResampler;
pub(crate) use sink::AudioOutputSink;
pub(crate) use source::AudioInputSource;

mod audio_frame;
mod audio_frame_data;
mod mute_flags;
mod noise_gate_control;
mod noise_gate_flags;
mod raw_level_meter;

pub use audio_frame::AudioFrame;
pub use audio_frame_data::AudioFrameData;
pub(crate) use mute_flags::MuteFlags;
pub use noise_gate_control::NoiseGateControl;
pub(crate) use raw_level_meter::RawLevelMeter;
pub(crate) use noise_gate_flags::NoiseGateFlags;

pub(crate) enum StreamTraitType {
    Input(InputStream),
    Output(OutputStream),
}

impl common::traits::StreamTrait for StreamTraitType {
    fn is_stopped(&self) -> bool {
        match self {
            Self::Input(stream) => stream.is_stopped(),
            Self::Output(stream) => stream.is_stopped(),
        }
    }

    async fn stop(&mut self) -> Result<(), anyhow::Error> {
        match self {
            Self::Input(stream) => stream.stop().await,
            Self::Output(stream) => stream.stop().await,
        }
    }

    async fn start(&mut self) -> Result<(), anyhow::Error> {
        match self {
            Self::Input(stream) => stream.start().await,
            Self::Output(stream) => stream.start().await,
        }
    }

    async fn metadata(&mut self, metadata: StreamMetadata) -> Result<(), anyhow::Error> {
        match self {
            Self::Input(stream) => stream.metadata(metadata).await,
            Self::Output(stream) => stream.metadata(metadata).await,
        }
    }
}

impl StreamTraitType {
    #[allow(unused)]
    pub fn get_device(&self) -> Option<AudioDevice> {
        match self {
            Self::Input(stream) => stream.device.clone(),
            Self::Output(stream) => stream.device.clone(),
        }
    }

    pub fn toggle(&self, event: StreamEvent) {
        match self {
            Self::Input(stream) => stream.toggle(event),
            Self::Output(stream) => stream.toggle(event),
        }
    }

    pub fn mute_status(&self) -> bool {
        match self {
            Self::Input(stream) => stream.mute_status(),
            Self::Output(stream) => stream.mute_status(),
        }
    }

    /// Capture and meter with nothing attached to the network. Input only — there is no
    /// output equivalent, because a level with no session behind it is a property of a
    /// microphone and an output stream has nothing to measure.
    pub async fn start_metering(&mut self) -> Result<(), anyhow::Error> {
        match self {
            Self::Input(stream) => stream.start_metering().await,
            Self::Output(_) => Err(AudioDeviceError::OutputNotMeterable.into()),
        }
    }

    pub fn reset_stats(&self) {
        match self {
            Self::Input(stream) => stream.reset_stats(),
            Self::Output(_) => {}
        }
    }

    /// Whether a session capture stream is supposed to be delivering frames right now.
    ///
    /// Always false for an output stream: there is no capture counter behind it, so absence
    /// there says nothing.
    pub fn capture_expected(&self) -> bool {
        match self {
            Self::Input(stream) => stream.capture_expected(),
            Self::Output(_) => false,
        }
    }
}
