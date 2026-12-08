use common::structs::SpatialAudioConfig;
use common::structs::audio::StreamMetadata;
use std::sync::{Arc, RwLock};

/// The last value of each output-stream setting that a stream rebuild has to restore.
#[derive(Default)]
pub struct StreamMetadataStore {
    current_player: RwLock<Option<String>>,
    spatial_audio_config: RwLock<Option<SpatialAudioConfig>>,
    panning_intensity: RwLock<Option<f32>>,
    jukebox_gain: RwLock<Option<f32>>,
    jukebox_muted: RwLock<Option<bool>>,
}

impl StreamMetadataStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_shared() -> Arc<Self> {
        Arc::new(Self::new())
    }

    /// Keeps `metadata` as the latest value of its key. The noise gate and the gain store are
    /// applied where they arrive and never restored from here, so they are not kept.
    pub fn record(&self, metadata: &StreamMetadata) {
        match metadata {
            StreamMetadata::CurrentPlayer(name) => Self::put(&self.current_player, name.clone()),
            StreamMetadata::SpatialAudioConfig(config) => {
                Self::put(&self.spatial_audio_config, config.clone())
            }
            StreamMetadata::PanningIntensity(value) => Self::put(&self.panning_intensity, *value),
            StreamMetadata::JukeboxGain(value) => Self::put(&self.jukebox_gain, *value),
            StreamMetadata::JukeboxMuted(value) => Self::put(&self.jukebox_muted, *value),
            StreamMetadata::UseNoiseGate(_)
            | StreamMetadata::NoiseGateSettings(_)
            | StreamMetadata::PlayerGainStore(_) => {}
        }
    }

    pub fn current_player(&self) -> Option<String> {
        Self::get(&self.current_player)
    }

    pub fn spatial_audio_config(&self) -> Option<SpatialAudioConfig> {
        Self::get(&self.spatial_audio_config)
    }

    pub fn panning_intensity(&self) -> Option<f32> {
        Self::get(&self.panning_intensity)
    }

    pub fn jukebox_gain(&self) -> Option<f32> {
        Self::get(&self.jukebox_gain)
    }

    pub fn jukebox_muted(&self) -> Option<bool> {
        Self::get(&self.jukebox_muted)
    }

    // A poisoned lock still holds the last complete write: every write replaces the whole value.
    fn put<T>(slot: &RwLock<Option<T>>, value: T) {
        let mut guard = slot.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(value);
    }

    fn get<T: Clone>(slot: &RwLock<Option<T>>) -> Option<T> {
        slot.read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}
