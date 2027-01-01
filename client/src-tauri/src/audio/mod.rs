use common::structs::packet::QuicNetworkPacket;

pub(crate) mod actions;
mod audio_action_error;
mod audio_command_error;
mod audio_device_error;
pub mod backend;
pub mod cue;
mod default_endpoint;
pub(crate) mod device;
mod device_cpal;
mod device_lookup;
pub mod encode;
mod native_device_id;
pub mod recording;
mod resampling;
pub mod spatial;
pub(crate) mod speaker_test;
pub mod tone;

pub mod stream;

pub use common::consts::audio::BUFFER_SIZE;
pub use common::structs::audio::{AudioDevice, AudioDeviceHost, AudioDeviceType, StreamConfig};

pub use actions::AudioActionsManager;
pub use audio_action_error::AudioActionError;
pub use audio_command_error::AudioCommandError;
pub use audio_device_error::AudioDeviceError;
pub use stream::device_fault::{DeviceFault, DeviceFaultReporter};
pub use stream::stream_manager::source::CaptureBridge;
pub use default_endpoint::DefaultEndpoint;
pub use device::AudioDeviceEnumerator;
pub use device_cpal::AudioDeviceCpal;
pub use device_lookup::DeviceLookup;
pub use native_device_id::NativeDeviceId;
#[allow(unused_imports)]
pub use resampling::AudioResampling;
// Re-exported for the same reason as the watchdog below: the cue a mute change earns is a
// decision rule worth testing without an audio device, and the tone it renders is the one
// part of an audible cue a test can observe at all.
pub use cue::{Cue, CueAnnouncer, CuePolicy, CueSink};
// Re-exported rather than opening `stream`: the watchdog's decision rule is a behavioural
// contract worth testing on its own, and the rest of that module is not.
pub use stream::capture_watchdog::{CaptureVerdict, CaptureWatchdog};
// Re-exported for the same reason as the watchdog above: how many times a failing stream is
// rebuilt, and when to give up, is a decision rule worth testing without an audio device.
pub use stream::capture_availability::CaptureAvailability;
pub use stream::device_return::DeviceReturn;
pub use stream::rebuild_breaker::{RebuildBreaker, RebuildVerdict};
// Same reason: what makes a level worth a webview message, and how a measured RMS becomes a
// step, are both decision rules worth testing without an audio device or a webview.
pub use backend::AudioBackend;
pub(crate) use recording::RecordingManager;
pub use speaker_test::Chime;
pub(crate) use speaker_test::SpeakerTest;
pub(crate) use stream::AudioStreamManager;
pub use stream::level_bus::{LevelBus, LevelEmitPolicy, LoudnessTracker, TrackedPeer};
pub use stream::stream_manager::device_lease::DeviceLease;
pub use stream::stream_manager::job_set::JobSet;
pub use stream::stream_manager::metadata_store::StreamMetadataStore;
pub use stream::stream_manager::{
    AudioFrame, AudioFrameData, AudioResampler, InputEncoder, InputLevelPeak, InputProcessCore,
    NoiseGateControl,
};

#[derive(Debug, Clone)]
pub(crate) struct AudioPacket {
    pub data: QuicNetworkPacket,
}

#[cfg(test)]
mod tests;
