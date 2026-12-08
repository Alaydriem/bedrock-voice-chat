use audio_gate::NoiseGate;
use common::consts::OPUS_FRAME_DURATION_MS;
use common::structs::audio::NoiseGateSettings;
use once_cell::sync::Lazy;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The noise gate the capture path reads: whether it is on, and its current settings.
///
/// Settings carry a change counter. A capture core remembers the counter it built its gate
/// from and applies new settings only when the counter has moved, so a write is seen once by
/// every core rather than consumed by whichever reads it first.
pub struct NoiseGateControl {
    enabled: AtomicBool,
    settings: Mutex<NoiseGateSettings>,
    generation: AtomicU64,
}

impl NoiseGateControl {
    pub fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            settings: Mutex::new(NoiseGateSettings::default()),
            generation: AtomicU64::new(0),
        }
    }

    /// The process-wide control the capture path and the metadata handler share.
    pub fn global() -> &'static Self {
        static GLOBAL: Lazy<NoiseGateControl> = Lazy::new(NoiseGateControl::new);
        &GLOBAL
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_settings(&self, settings: NoiseGateSettings) {
        *self
            .settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = settings;
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub fn settings(&self) -> NoiseGateSettings {
        self.settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// How many silent 20 ms frames follow speech before sending stops: the release time in
    /// frames, never fewer than two.
    pub fn tail_frames(settings: &NoiseGateSettings) -> u32 {
        (settings.release_rate / OPUS_FRAME_DURATION_MS as f32)
            .ceil()
            .max(2.0) as u32
    }

    pub fn build_gate(settings: &NoiseGateSettings, sample_rate: u32, channels: u16) -> NoiseGate {
        NoiseGate::new(
            settings.open_threshold,
            settings.close_threshold,
            sample_rate as f32,
            if channels == 1 { 1 } else { 2 },
            settings.release_rate,
            settings.attack_rate,
            settings.hold_time,
        )
    }
}

impl Default for NoiseGateControl {
    fn default() -> Self {
        Self::new()
    }
}
