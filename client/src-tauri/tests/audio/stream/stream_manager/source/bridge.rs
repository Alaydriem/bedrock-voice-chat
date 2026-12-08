use audio_gate::NoiseGate;
use bvc_client_lib::BridgeInputSource;
use bvc_client_lib::audio::{AudioFrame, AudioResampler, InputProcessCore, LevelBus};
use bvc_client_lib::diagnostics::InputPipelineStats;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn sine_440_48k_mono(frames: usize) -> Vec<f32> {
    let sample_rate = 48000.0_f32;
    let freq = 440.0_f32;
    (0..frames)
        .map(|n| (2.0 * std::f32::consts::PI * freq * n as f32 / sample_rate).sin() * 0.5)
        .collect()
}

// Drive an InputProcessCore from a BridgeInputSource feed loop and assert
// frames arrive on the producer.
#[test]
fn fake_source_feeds_frames_through_processing_core() {
    let (chunk_tx, chunk_rx) = flume::unbounded::<Vec<f32>>();
    let mut src = BridgeInputSource::new(chunk_rx, 48000, 1);

    let (producer, consumer) = flume::bounded::<AudioFrame>(10000);
    let shutdown = Arc::new(AtomicBool::new(false));

    let gate = NoiseGate::new(-36.0, -54.0, src.sample_rate() as f32, 1, 100.0, 1.0, 150.0);
    let audio_resampler = match AudioResampler::new_if_needed(src.sample_rate()) {
        Some(Ok(r)) => Some(r),
        _ => None,
    };

    // Its own counters. This bridge drives a test source rather than a capture device, so its
    // frame accounting must not be reported as a real microphone's.
    // No meter here: this bridge drives a test source, and there is no window for a level to
    // reach. The raw emitter is absent and the bus is its own, so neither can be mistaken
    // for a real microphone's.
    let mut core = InputProcessCore::new(
        gate,
        audio_resampler,
        src.channels(),
        src.sample_rate(),
        2,
        producer,
        Arc::new(InputPipelineStats::new()),
        None,
        LevelBus::new_shared(),
        0,
    );

    let shutdown_thread = shutdown.clone();
    let handle = std::thread::spawn(move || {
        src.drive(|frame| {
            if shutdown_thread.load(Ordering::Relaxed) {
                return;
            }
            core.process(frame);
        });
    });

    // Send a 440 Hz sine through the bridge as 20 ms (960 sample) chunks
    let signal = sine_440_48k_mono(960 * 25);
    for chunk in signal.chunks(960) {
        chunk_tx.send(chunk.to_vec()).unwrap();
    }

    // Drop the sender so drive() returns and the loop ends
    drop(chunk_tx);
    handle.join().unwrap();

    let frames: Vec<AudioFrame> = consumer.drain().collect();
    assert!(
        !frames.is_empty(),
        "expected frames from the fake feed loop, got {}",
        frames.len()
    );
}
