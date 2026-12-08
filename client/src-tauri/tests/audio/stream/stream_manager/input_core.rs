use audio_gate::NoiseGate;
use bvc_client_lib::audio::{AudioFrame, InputProcessCore, LevelBus};
use bvc_client_lib::diagnostics::InputPipelineStats;
use std::sync::Arc;

fn make_gate_disabled() -> NoiseGate {
    NoiseGate::new(-36.0, -54.0, 48000.0, 1, 100.0, 1.0, 150.0)
}

fn sine_440_48k_mono(frames: usize) -> Vec<f32> {
    let sample_rate = 48000.0_f32;
    let freq = 440.0_f32;
    (0..frames)
        .map(|n| (2.0 * std::f32::consts::PI * freq * n as f32 / sample_rate).sin() * 0.5)
        .collect()
}

fn core(tail_frame_count: u32, producer: flume::Sender<AudioFrame>) -> InputProcessCore {
    // 48 kHz mono → no resampler needed
    let (level_tx, _) = flume::unbounded();
    InputProcessCore::new(
        make_gate_disabled(),
        None,
        1,
        48000,
        tail_frame_count,
        producer,
        Arc::new(InputPipelineStats::new()),
        Some(level_tx),
        LevelBus::new_shared(),
        0,
    )
}

fn run_once() -> Vec<AudioFrame> {
    let (producer, consumer) = flume::bounded::<AudioFrame>(10000);
    let mut core = core(2, producer);

    // 20 ms at 48 kHz = 960 frames per chunk
    let chunk_frames = 960usize;
    let total_chunks = 50usize;
    let signal = sine_440_48k_mono(chunk_frames * total_chunks);

    for chunk in signal.chunks(chunk_frames) {
        core.process(chunk);
    }

    // Drop the core so the producer is dropped and the receiver drains cleanly
    drop(core);

    consumer.drain().collect()
}

fn encoded_bytes(frames: &[AudioFrame]) -> Vec<u8> {
    let mut out = Vec::new();
    for frame in frames {
        if let AudioFrame::F32(data) = frame {
            for sample in &data.pcm {
                out.extend_from_slice(&sample.to_le_bytes());
            }
        }
    }
    out
}

fn pcm_lengths(frames: &[AudioFrame]) -> Vec<usize> {
    frames
        .iter()
        .map(|frame| match frame {
            AudioFrame::F32(data) => data.pcm.len(),
            _ => 0,
        })
        .collect()
}

#[test]
fn input_process_core_produces_stable_deterministic_frames() {
    let first = run_once();
    let second = run_once();

    // A nonzero, stable number of frames is emitted from the 440 Hz tone
    assert!(
        !first.is_empty(),
        "expected nonzero AudioFrame output, got {}",
        first.len()
    );

    // Deterministic across two identical runs
    assert_eq!(
        first.len(),
        second.len(),
        "frame count differed across identical runs: {} vs {}",
        first.len(),
        second.len()
    );

    assert_eq!(
        encoded_bytes(&first),
        encoded_bytes(&second),
        "PCM payload differed across identical runs"
    );
}

#[test]
fn frames_are_960_samples_whatever_the_callback_size() {
    let (producer, consumer) = flume::bounded::<AudioFrame>(10000);
    let mut core = core(2, producer);

    let signal = sine_440_48k_mono(960 * 50);
    for chunk in signal.chunks(480) {
        core.process(chunk);
    }
    drop(core);

    let frames: Vec<AudioFrame> = consumer.drain().collect();
    assert_eq!(frames.len(), 50);
    assert!(pcm_lengths(&frames).iter().all(|&len| len == 960));
}

#[test]
fn tail_counts_twenty_millisecond_frames() {
    let (producer, consumer) = flume::bounded::<AudioFrame>(10000);
    let mut core = core(2, producer);

    let mut signal = sine_440_48k_mono(960 * 10);
    signal.extend(std::iter::repeat_n(0.0, 960 * 10));
    for chunk in signal.chunks(480) {
        core.process(chunk);
    }
    drop(core);

    let frames: Vec<AudioFrame> = consumer.drain().collect();
    assert_eq!(frames.len(), 12);
}
