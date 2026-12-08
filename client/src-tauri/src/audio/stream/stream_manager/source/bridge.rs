use super::super::frame_clock::FrameClock;

const FRAME_SAMPLES: usize = 960;

const FRAME_INTERVAL_MS: f64 = 20.0;

// Pull-based fake microphone. The orchestrator fills the bridge receiver with
// variable-size PCM chunks; this source accumulates them and clocks out exactly
// 960-sample (20 ms @ 48 kHz) mono frames on a FrameClock cadence so the real
// input pipeline and QUIC send path see real-time-paced input rather than one
// burst that overruns the bounded datagram queue.
pub struct BridgeInputSource {
    rx: flume::Receiver<Vec<f32>>,
    sample_rate: u32,
    channels: u16,
    pending: std::collections::VecDeque<f32>,
    clock: Option<FrameClock>,
}

impl BridgeInputSource {
    pub fn new(rx: flume::Receiver<Vec<f32>>, sample_rate: u32, channels: u16) -> Self {
        Self {
            rx,
            sample_rate,
            channels,
            pending: std::collections::VecDeque::new(),
            clock: None,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    // Drives the input processing core from the bridge feed: pulls clocked frames
    // and pushes each into the same sink closure the real cpal callback calls, so
    // both paths converge on one InputProcessCore driver with no queue hop.
    pub fn drive<F>(&mut self, mut sink: F)
    where
        F: FnMut(&[f32]),
    {
        while let Some(frame) = self.next_frame() {
            sink(&frame);
        }
    }

    // Clocks out the next 960-sample mono frame at an accurate 20 ms cadence.
    // Pulls PCM from the bridge receiver into an internal buffer, blocking until
    // a full frame's worth is available, then waits for the next 20 ms slot
    // before returning. None once the bridge closes and the buffer is drained.
    fn next_frame(&mut self) -> Option<Vec<f32>> {
        while self.pending.len() < FRAME_SAMPLES {
            match self.rx.recv() {
                Ok(chunk) => self.pending.extend(chunk),
                Err(_) => {
                    if self.pending.is_empty() {
                        return None;
                    }
                    break;
                }
            }
        }

        let take = FRAME_SAMPLES.min(self.pending.len());
        let mut frame: Vec<f32> = self.pending.drain(..take).collect();
        if frame.len() < FRAME_SAMPLES {
            frame.resize(FRAME_SAMPLES, 0.0);
        }

        // Start the clock on first frame so its zero point is the first emit.
        let clock = self
            .clock
            .get_or_insert_with(|| FrameClock::new(FRAME_INTERVAL_MS));
        clock.wait_next();

        Some(frame)
    }
}
