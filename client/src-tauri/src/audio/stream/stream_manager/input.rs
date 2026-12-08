use super::resampler::AudioResampler;

use super::input_core::InputProcessCore;
use super::source::{AudioInputSource, CaptureConfig};
use super::{AudioFrame, InputEncoder, NoiseGateControl, RawLevelMeter};
use super::{DeviceLease, JobSet};
use crate::NetworkPacket;
use crate::audio::recording::RecordingProducer;
use crate::audio::stream::RecoverySender;
use crate::audio::{AudioDevice, AudioDeviceError};
#[cfg(feature = "bedrock-protocol")]
use crate::bedrock::BedrockPlayerStateCache;
use common::structs::audio::{StreamEvent, StreamMetadata};
use once_cell::sync::Lazy;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tauri_plugin_curia::curia;
use tauri_plugin_store::StoreExt;

/// Indicator for if the Input Stream should be muted
pub(crate) static MUTE_INPUT_STREAM: Lazy<AtomicBool> = Lazy::new(|| AtomicBool::new(false));

pub(crate) struct InputStream {
    pub device: Option<AudioDevice>,
    source: AudioInputSource,
    pub bus: Arc<flume::Sender<NetworkPacket>>,
    jobs: JobSet,
    // Whether a session stream is meant to be capturing right now, which is the only thing that
    // makes an absent frame count a fault rather than an idle client. `jobs` cannot answer it:
    // its handles outlive a capture callback that stopped being called, which is exactly the
    // failure the watchdog exists to catch.
    capture_expected: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    stream: DeviceLease<rodio::cpal::Stream>,
    #[allow(unused)]
    app_handle: tauri::AppHandle,
    recording_producer: Option<Arc<RecordingProducer>>,
    recording_active: Option<Arc<AtomicBool>>,
    recovery_tx: RecoverySender,
    input_stats: Arc<crate::diagnostics::InputPipelineStats>,
    // Where this microphone's level goes in a session, and the only thing that publishes it.
    levels: Arc<crate::audio::stream::level_bus::LevelBus>,
    // A protected group's gate. While it is protected every frame is sealed, or not sent at all.
    protected_gate: Arc<crate::groups::protected::SealGate>,
    // Whether to also publish the unquantised capture level at capture rate. True only for
    // the setup screen's metering stream; see `listener`.
    raw_levels: bool,
    #[cfg(feature = "bedrock-protocol")]
    player_state_cache: Option<Arc<BedrockPlayerStateCache>>,
}

impl common::traits::StreamTrait for InputStream {
    async fn metadata(&mut self, metadata: StreamMetadata) -> Result<(), anyhow::Error> {
        curia::debug!("setting input stream metadata", {
            io: "input",
            metadata: format!("{metadata:?}"),
        });
        match metadata {
            StreamMetadata::UseNoiseGate(enabled) => {
                NoiseGateControl::global().set_enabled(enabled);
            }
            StreamMetadata::NoiseGateSettings(settings) => {
                NoiseGateControl::global().set_settings(settings);
            }
            // Output settings: the input stream has nothing to apply them to.
            _ => {}
        };

        Ok(())
    }

    async fn stop(&mut self) -> Result<(), anyhow::Error> {
        if self.jobs.is_empty() && !self.stream.is_held() {
            return Ok(());
        }

        // Cleared first. A stop that raced the watchdog's read would otherwise be seen as a
        // stream that stopped delivering, and answered with a restart of the stream the caller
        // is in the middle of shutting down.
        self.capture_expected.store(false, Ordering::Relaxed);

        self.shutdown.store(true, Ordering::SeqCst);

        // Before the join, not after: the capture callback owns the only sender into the frame
        // channel, so the sender job's `recv_async` ends when this drops.
        self.stream.release().await;

        if !self.jobs.settle(Self::STOP_GRACE).await {
            curia::warn!("input stream jobs did not finish within the grace window; aborting them", {
                io: "input",
            });
        }

        Ok(())
    }

    fn is_stopped(&self) -> bool {
        // Both, because either can be the only thing running: the session stream has a sender task
        // and a device, the setup screen's metering stream has only a device.
        self.jobs.is_empty() && !self.stream.is_held()
    }

    #[tracing::instrument(skip(self))]
    async fn start(&mut self) -> Result<(), anyhow::Error> {
        self.shutdown.store(false, Ordering::SeqCst);
        self.raw_levels = false;

        let mut jobs = vec![];

        let (producer, consumer) = flume::bounded::<AudioFrame>(1000);

        // Get current player name from store before starting (fail fast if not set)
        let store = self
            .app_handle
            .store("store.json")
            .map_err(|e| AudioDeviceError::StoreAccess(e.to_string()))?;

        let current_player_name = store
            .get("current_player")
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .ok_or(AudioDeviceError::MissingCurrentPlayer)?;

        // Resolve capture parameters once for the active source variant. The listener
        // (gate/resampler/core) derives from this, so it never branches on the source kind.
        let capture_config = self.source.resolve_config(&self.device)?;
        // The recording header's channel count: the device's for mono or stereo, otherwise mono.
        let recording_channels = match capture_config.stream.channels {
            1 => 1,
            2 => 2,
            _ => 1,
        };

        // Open the capture device. The cpal callback is driven by the device rather than by a
        // task of ours, so this contributes no job — it leaves the stream on `self.stream`.
        match self.listener(capture_config, producer, self.shutdown.clone()) {
            Ok(stream) => self.stream.hold(stream).await,
            Err(e) => {
                curia::error!("input listener failed to start", {
                    defect: crate::logging::Defect::AudioDeviceLost,
                    io: "input",
                    error: e.to_string(),
                });
                return Err(e);
            }
        };

        // Send the PCM data to the network sender
        match InputEncoder::new(
            self.bus.clone(),
            self.protected_gate.clone(),
            self.recording_producer.clone(),
            self.recording_active.clone(),
            current_player_name,
            recording_channels,
        ) {
            Ok(encoder) => jobs.push(encoder.spawn(consumer, self.shutdown.clone())),
            Err(e) => {
                curia::error!("input sender failed to start", {
                    defect: crate::logging::Defect::AudioDeviceLost,
                    io: "input",
                    error: e.to_string(),
                });
                return Err(e.into());
            }
        };

        self.jobs = JobSet::from(jobs);
        // Last, so the watchdog only ever arms over a stream that reached the end of start().
        self.capture_expected.store(true, Ordering::Relaxed);
        Ok(())
    }
}

impl InputStream {
    /// How long a stop waits for its own jobs before killing them. A backstop, not a schedule.
    const STOP_GRACE: Duration = Duration::from_millis(500);

    /// Capture and meter, without encoding or transmitting anything.
    ///
    /// What the setup screen's microphone test needs. It is `start` minus the network
    /// sender and minus the `current_player` requirement, and it deliberately reuses
    /// `listener` rather than growing a second capture path: the gate, the resampler,
    /// the processing core and the level emitter are then provably the same ones the
    /// real stream uses, so a meter that reads correctly here is evidence about the
    /// pipeline that will carry the user's voice.
    ///
    /// The consumer is dropped immediately, so `try_send` in the processing core fails
    /// from the first frame and the PCM is discarded where it is produced. Nothing
    /// queues and nothing is held.
    pub async fn start_metering(&mut self) -> Result<(), anyhow::Error> {
        self.shutdown.store(false, Ordering::SeqCst);
        // The one place the unquantised level is still published. See `listener`.
        self.raw_levels = true;

        let (producer, consumer) = flume::bounded::<AudioFrame>(1);
        drop(consumer);

        let capture_config = self.source.resolve_config(&self.device)?;

        let stream = self
            .listener(capture_config, producer, self.shutdown.clone())
            .inspect_err(|e| {
                curia::error!("input metering listener failed to start", {
                    io: "input",
                    error: format!("{e:?}"),
                })
            })?;
        self.stream.hold(stream).await;

        // No jobs: metering is the capture callback and nothing else. `self.stream` is what says
        // this is running, which is why `is_stopped` reads both.
        self.jobs = JobSet::empty();
        Ok(())
    }

    /// Discard capture accounting, so the next stream is measured from zero.
    pub fn reset_stats(&self) {
        self.input_stats.reset();
    }

    /// Whether a session stream is supposed to be delivering frames right now.
    ///
    /// False for the setup screen's metering stream: it has no session to be rebuilt into, and
    /// `restart` would try to open the full network path for a client that has not connected.
    pub fn capture_expected(&self) -> bool {
        self.capture_expected.load(Ordering::Relaxed)
    }

    pub fn new(
        device: Option<AudioDevice>,
        source: AudioInputSource,
        bus: Arc<flume::Sender<NetworkPacket>>,
        app_handle: tauri::AppHandle,
        recording_producer: Option<Arc<RecordingProducer>>,
        recording_active: Option<Arc<AtomicBool>>,
        recovery_tx: RecoverySender,
        input_stats: Arc<crate::diagnostics::InputPipelineStats>,
        levels: Arc<crate::audio::stream::level_bus::LevelBus>,
        protected_gate: Arc<crate::groups::protected::SealGate>,
        #[cfg(feature = "bedrock-protocol")] player_state_cache: Option<
            Arc<BedrockPlayerStateCache>,
        >,
    ) -> Self {
        Self {
            device,
            source,
            bus,
            jobs: JobSet::empty(),
            stream: DeviceLease::empty(),
            capture_expected: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(AtomicBool::new(false)),
            app_handle: app_handle.clone(),
            recording_producer,
            recording_active,
            recovery_tx,
            input_stats,
            levels,
            protected_gate,
            raw_levels: false,
            #[cfg(feature = "bedrock-protocol")]
            player_state_cache,
        }
    }

    // Builds the noise gate, resampler, and processing core from the resolved
    // capture config, then hands the core's push sink to the active source. The
    // source decides where frames originate — a live cpal callback or the test
    // bridge — while the gate/resampler/core wiring stays identical for both.
    // Returns the device handle for the caller to lease.
    fn listener(
        &mut self,
        config: CaptureConfig,
        producer: flume::Sender<AudioFrame>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<Option<rodio::cpal::Stream>, anyhow::Error> {
        let recovery_tx = self.recovery_tx.clone();
        let device = self.device.clone();

        let source = std::mem::replace(&mut self.source, AudioInputSource::Cpal);

        let sample_rate = config.stream.sample_rate;
        let channels = config.stream.channels;

        // The generation first: a settings write that lands between the two reads leaves the core
        // one generation behind, and it applies that write on its first gated frame.
        let gate_control = NoiseGateControl::global();
        let gate_generation = gate_control.generation();
        let noise_gate_settings = gate_control.settings();
        let gate = NoiseGateControl::build_gate(&noise_gate_settings, sample_rate, channels);
        let tail_frame_count = NoiseGateControl::tail_frames(&noise_gate_settings);

        // Create resampler if the source sample rate is not 48 kHz
        let audio_resampler = match AudioResampler::new_if_needed(sample_rate) {
            Some(Ok(r)) => {
                curia::warn!("input device sample rate requires resampling to 48 kHz; a device that supports 48 kHz natively performs better", {
                    io: "input",
                    sample_rate: sample_rate,
                });
                Some(r)
            }
            Some(Err(e)) => {
                curia::error!("failed to create audio resampler", {
                    defect: crate::logging::Defect::AudioDeviceRebuildFailed,
                    io: "input",
                    error: e.to_string(),
                });
                None
            }
            None => None,
        };

        // The raw level meter runs for the setup screen only; a session publishes through
        // `LevelBus` and starts no meter at all.
        let level_tx = self
            .raw_levels
            .then(|| RawLevelMeter::spawn(self.app_handle.clone()));

        // The processing core owns the gate, resampler, buffers, and silence/tail
        // state. Its push sink is driven directly from the source so the real path
        // stays callback-driven with no intervening queue.
        let mut core = InputProcessCore::new(
            gate,
            audio_resampler,
            channels,
            sample_rate,
            tail_frame_count,
            producer,
            self.input_stats.clone(),
            level_tx,
            self.levels.clone(),
            gate_generation,
        );

        let process = move |data: &[f32]| {
            core.process(data);
        };

        let driver = source.drive(config, device, process, shutdown, recovery_tx)?;
        Ok(driver.stream)
    }

    pub fn toggle(&self, event: StreamEvent) {
        match event {
            StreamEvent::Mute => {
                let current_state = MUTE_INPUT_STREAM.load(Ordering::Relaxed);
                MUTE_INPUT_STREAM.store(!current_state, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    pub fn mute_status(&self) -> bool {
        MUTE_INPUT_STREAM.load(Ordering::Relaxed)
    }
}
