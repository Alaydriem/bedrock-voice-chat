use super::input::MUTE_INPUT_STREAM;
use super::resampler::AudioResampler;
use super::{AudioFrame, AudioFrameData, NoiseGateControl};
use audio_gate::NoiseGate;
use common::consts::audio::BUFFER_SIZE;
use common::structs::audio::InputLevel;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri_plugin_curia::curia;

use crate::audio::stream::level_bus::{LevelBus, LoudnessTracker};
use crate::diagnostics::InputPipelineStats;

// Owned processing core for the input pipeline: noise gate, channel conversion,
// resampling, framing into 20 ms frames, and silence/tail gating, terminating in an
// AudioFrame::F32 send.
//
// Runs on the capture callback. Every buffer is allocated up front and reused; the only
// allocation per callback is the `Vec` of a frame that is sent.
pub struct InputProcessCore {
    gate: NoiseGate,
    audio_resampler: Option<AudioResampler>,
    src_channels: u16,
    #[allow(dead_code)]
    src_sample_rate: u32,
    pcm_buffer: Vec<f32>,
    // The callback's samples after downmixing, before resampling.
    mono: Vec<f32>,
    // 48 kHz mono samples waiting to fill a 20 ms frame. Whatever is left after the full frames
    // carries into the next callback.
    framer: Vec<f32>,
    consecutive_silent_frames: u32,
    tail_frame_count: u32,
    // The `NoiseGateControl` generation the gate's settings came from.
    gate_generation: u64,
    producer: flume::Sender<AudioFrame>,
    stats: Arc<InputPipelineStats>,
    // A channel rather than an AppHandle: an AppHandle-bearing field drags the
    // Tauri GUI into test binaries through drop glue. The owner emits.
    //
    // `None` in a session. The unquantised level at capture rate is the setup screen's
    // calibration meter and nothing else; a session publishes through `levels` instead.
    level_tx: Option<flume::Sender<InputLevel>>,
    // Where the meter's state goes in a session. Written every frame and read by one publisher
    // on its own schedule, so this costs two atomic stores in the callback and nothing else.
    levels: Arc<LevelBus>,
    loudness: LoudnessTracker,
}

impl InputProcessCore {
    // Samples in one 20 ms frame at 48 kHz.
    const FRAME_SAMPLES: usize = BUFFER_SIZE as usize;

    // Initial scratch size. A device whose callback is larger grows the buffers once, on its
    // first callback, and never again.
    const SCRATCH_SAMPLES: usize = 4096;

    pub fn new(
        gate: NoiseGate,
        audio_resampler: Option<AudioResampler>,
        src_channels: u16,
        src_sample_rate: u32,
        tail_frame_count: u32,
        producer: flume::Sender<AudioFrame>,
        stats: Arc<InputPipelineStats>,
        level_tx: Option<flume::Sender<InputLevel>>,
        levels: Arc<LevelBus>,
        gate_generation: u64,
    ) -> Self {
        Self {
            gate,
            audio_resampler,
            src_channels,
            src_sample_rate,
            pcm_buffer: vec![0.0; Self::SCRATCH_SAMPLES],
            mono: Vec::with_capacity(Self::SCRATCH_SAMPLES),
            framer: Vec::with_capacity(Self::SCRATCH_SAMPLES + Self::FRAME_SAMPLES),
            consecutive_silent_frames: 0,
            tail_frame_count,
            gate_generation,
            producer,
            stats,
            level_tx,
            levels,
            loudness: LoudnessTracker::new(),
        }
    }

    pub fn process(&mut self, data: &[f32]) {
        let len = data.len();

        if self.pcm_buffer.len() < len {
            self.pcm_buffer.resize(len, 0.0);
        }

        self.pcm_buffer[..len].copy_from_slice(data);

        // If the noise gate is enabled, process data through it
        let control = NoiseGateControl::global();
        if control.enabled() {
            // Settings written since this gate was built are applied once, here, and only while
            // the gate is on: settings changed while it was off reach it when it is turned on.
            let generation = control.generation();
            if generation != self.gate_generation {
                let settings = control.settings();
                curia::debug!("updating noise gate settings", {
                    settings: format!("{settings:?}"),
                });
                self.gate.update(
                    settings.open_threshold,
                    settings.close_threshold,
                    settings.release_rate,
                    settings.attack_rate,
                    settings.hold_time,
                );
                self.tail_frame_count = NoiseGateControl::tail_frames(&settings);
                self.gate_generation = generation;
            }

            // Process the frame in-place through the gate
            self.gate.process_frame(&mut self.pcm_buffer[..len]);
        }

        // Convert to mono if stereo
        self.mono.clear();
        if self.src_channels == 2 {
            self.mono.extend(
                self.pcm_buffer[..len]
                    .chunks_exact(2)
                    .map(|lr| (lr[0] + lr[1]) / 2.0),
            );
        } else {
            self.mono.extend_from_slice(&self.pcm_buffer[..len]);
        }

        // Resample to 48 kHz if needed
        match self.audio_resampler.as_mut() {
            Some(resampler) => self.framer.extend_from_slice(resampler.process(&self.mono)),
            None => self.framer.extend_from_slice(&self.mono),
        }

        let mut start = 0;
        while self.framer.len() - start >= Self::FRAME_SAMPLES {
            self.emit_frame(start);
            start += Self::FRAME_SAMPLES;
        }

        // In place: the partial frame moves to the front, and the buffer keeps its capacity.
        self.framer.drain(..start);
    }

    // Decides one 20 ms frame, `framer[start..start + FRAME_SAMPLES]`: meters it, and sends it
    // when the gate passed it or it is part of the trailing silence after speech.
    fn emit_frame(&mut self, start: usize) {
        let frame = &self.framer[start..start + Self::FRAME_SAMPLES];

        // Silence and amplitude come out of one traversal. This is the capture
        // callback, so a second pass over the frame buys nothing.
        let mut sum_squares = 0.0f32;
        let mut nonzero = false;
        for &sample in frame.iter() {
            sum_squares += sample * sample;
            if sample != 0.0 {
                nonzero = true;
            }
        }
        let is_silent = !nonzero;
        let rms = (sum_squares / frame.len() as f32).sqrt();

        let is_muted = MUTE_INPUT_STREAM.load(Ordering::Relaxed);

        // A frame that survives the gate with any nonzero sample is a frame the gate passed. The
        // gate exposes no open/closed query of its own, so this is the observation a diagnostic
        // reports as gate state.
        //
        // A hard mute counts as closed regardless of what the gate did: muting does not zero the
        // samples, so reporting the gate open while the mic is muted would print "gate open" and
        // "muted true" side by side in the same report.
        self.stats.record_frame(is_silent || is_muted);

        // A frame that survived the gate with signal in it, and was not hard-muted, is a frame
        // somebody can hear. That is what drives the meter — not amplitude, which cannot tell a
        // loud frame the gate threw away from one that got through.
        let passing = !(is_silent || is_muted);

        // Two atomic stores. Nothing is queued and nothing is sent: the publisher reads this on
        // its own schedule and decides for itself whether it is worth a message. The callback
        // has a hard deadline, so it does no more work than this.
        self.levels.set_own(
            self.loudness
                .observe(if is_muted { 0.0 } else { rms }, passing),
        );

        // Dropped rather than queued when the consumer is behind: a meter rendering
        // a level from two seconds ago is worse than one that skips a frame.
        if let Some(level_tx) = &self.level_tx {
            let _ = level_tx.try_send(InputLevel {
                rms: if is_muted { 0.0 } else { rms },
                gate_open: passing,
            });
        }

        let send = if is_muted {
            // Hard mute: reset state, send nothing
            self.consecutive_silent_frames = 0;
            false
        } else if !is_silent {
            // Gate is open — real audio, reset counter, send frame
            self.consecutive_silent_frames = 0;
            true
        } else if self.consecutive_silent_frames < self.tail_frame_count {
            // Gate just closed — send trailing silence frame
            self.consecutive_silent_frames += 1;
            true
        } else {
            false
        };

        if send {
            let captured_at_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;

            if self
                .producer
                .try_send(AudioFrame::F32(AudioFrameData {
                    pcm: frame.to_vec(),
                    captured_at_ms,
                }))
                .is_ok()
            {
                self.stats.record_sent();
            }
        }
    }
}
