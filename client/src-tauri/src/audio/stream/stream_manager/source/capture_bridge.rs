use crate::audio::DeviceFaultReporter;
use rodio::DeviceTrait;
use rodio::cpal::{
    self, FromSample, InputCallbackInfo, SampleFormat, SizedSample, StreamConfig,
};
use std::sync::{Arc, Mutex};

/// Turns a capture device's samples into the f32 frames the input pipeline runs on.
///
/// One instance lives inside each converting capture callback and owns its scratch buffer,
/// so the real-time thread fills the same allocation on every callback.
pub struct CaptureBridge {
    scratch: Vec<f32>,
}

impl CaptureBridge {
    pub fn new() -> Self {
        Self {
            scratch: Vec::new(),
        }
    }

    /// The capture formats BVC accepts. I24 is deliberately absent.
    pub fn supports(format: SampleFormat) -> bool {
        matches!(
            format,
            SampleFormat::F32 | SampleFormat::F64 | SampleFormat::I32 | SampleFormat::I16
        )
    }

    /// Replaces the scratch buffer's contents with `data` as f32 and returns it.
    pub fn convert<T>(&mut self, data: &[T]) -> &[f32]
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        self.scratch.clear();
        self.scratch
            .extend(data.iter().map(|&sample| f32::from_sample_(sample)));
        &self.scratch
    }

    /// Builds a capture stream that hands f32 frames to `process`. F32 frames pass through
    /// with no copy.
    pub(crate) fn build(
        device: &cpal::Device,
        config: StreamConfig,
        format: SampleFormat,
        process: Arc<Mutex<dyn FnMut(&[f32]) + Send>>,
        fault: &DeviceFaultReporter,
    ) -> Result<cpal::Stream, cpal::Error> {
        if !Self::supports(format) {
            return Err(cpal::Error::new(cpal::ErrorKind::UnsupportedConfig));
        }

        // Poisoning is recovered from rather than propagated: a `lock()` that returns `Err`
        // once returns it for the rest of the process, so skipping the frame on `Err` would
        // silence the microphone permanently after one panic in the processing core.
        match format {
            SampleFormat::F32 => device.build_input_stream(
                config,
                move |data: &[f32], _: &InputCallbackInfo| {
                    let mut process = process.lock().unwrap_or_else(|e| e.into_inner());
                    process(data);
                },
                fault.callback(),
                None,
            ),
            SampleFormat::F64 => Self::build_converting::<f64>(device, config, process, fault),
            SampleFormat::I32 => Self::build_converting::<i32>(device, config, process, fault),
            SampleFormat::I16 => Self::build_converting::<i16>(device, config, process, fault),
            _ => unreachable!("supports() admits only the formats matched above"),
        }
    }

    fn build_converting<T>(
        device: &cpal::Device,
        config: StreamConfig,
        process: Arc<Mutex<dyn FnMut(&[f32]) + Send>>,
        fault: &DeviceFaultReporter,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample + Send + 'static,
        f32: FromSample<T>,
    {
        let mut bridge = Self::default();
        device.build_input_stream(
            config,
            move |data: &[T], _: &InputCallbackInfo| {
                let frames = bridge.convert(data);
                let mut process = process.lock().unwrap_or_else(|e| e.into_inner());
                process(frames);
            },
            fault.callback(),
            None,
        )
    }
}

impl Default for CaptureBridge {
    fn default() -> Self {
        Self::new()
    }
}
