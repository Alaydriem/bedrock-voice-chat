use crate::audio::{AudioDeviceError, AudioResampling};
use audioadapter_buffers::direct::SequentialSlice;
use rubato::{Fft, FixedSync, Resampler};

/// Audio resampler for converting any sample rate to 48 kHz (Opus native rate)
///
/// Runs on the capture callback, so `process` allocates nothing once its buffers have grown to
/// the device's callback size.
pub struct AudioResampler {
    resampler: Fft<f32>,
    input_buffer: Vec<f32>,
    input_frames_needed: usize,
    // One resampler chunk's output, sized for the largest chunk the resampler can produce.
    chunk_output: Vec<f32>,
    // Everything one `process` call produced; the slice `process` returns borrows it.
    output: Vec<f32>,
    source_rate: u32,
}

impl AudioResampler {
    /// Create resampler for source_rate → 48 kHz conversion
    /// Returns None if source rate is already 48 kHz (no resampling needed)
    pub fn new_if_needed(source_rate: u32) -> Option<Result<Self, AudioDeviceError>> {
        if source_rate == AudioResampling::OPUS_SAMPLE_RATE {
            return None;
        }

        // Chunk size = 20ms of audio at source rate
        let chunk_size = (source_rate / 50) as usize;

        // Lower sub_chunks on mobile for performance
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let sub_chunks = 1;

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let sub_chunks = 2;

        let resampler = match Fft::<f32>::new(
            source_rate as usize,
            AudioResampling::OPUS_SAMPLE_RATE as usize,
            chunk_size,
            sub_chunks,
            // mono
            1,
            FixedSync::Input,
        ) {
            Ok(r) => r,
            Err(e) => return Some(Err(AudioDeviceError::ResamplerInit(format!("{e:?}")))),
        };

        let input_frames_needed = resampler.input_frames_next();
        let output_frames_max = resampler.output_frames_max();

        Some(Ok(Self {
            resampler,
            input_buffer: Vec::with_capacity(chunk_size * 2),
            input_frames_needed,
            chunk_output: vec![0.0; output_frames_max],
            output: Vec::with_capacity(output_frames_max * 2),
            source_rate,
        }))
    }

    /// Returns the source sample rate this resampler was created for
    pub fn source_rate(&self) -> u32 {
        self.source_rate
    }

    /// Process mono PCM samples, returns resampled output at 48 kHz.
    ///
    /// The slice borrows a buffer this resampler reuses, so it is valid until the next call.
    pub fn process(&mut self, input: &[f32]) -> &[f32] {
        self.input_buffer.extend_from_slice(input);
        self.output.clear();

        let mut consumed = 0;
        while self.input_buffer.len() - consumed >= self.input_frames_needed {
            let chunk = &self.input_buffer[consumed..consumed + self.input_frames_needed];
            let chunk_frames = self.chunk_output.len();
            let (Ok(input_adapter), Ok(mut output_adapter)) = (
                SequentialSlice::new(chunk, 1, chunk.len()),
                SequentialSlice::new_mut(&mut self.chunk_output, 1, chunk_frames),
            ) else {
                break;
            };

            if let Ok((_, written)) =
                self.resampler
                    .process_into_buffer(&input_adapter, &mut output_adapter, None)
            {
                self.output.extend_from_slice(&self.chunk_output[..written]);
            }

            consumed += self.input_frames_needed;
            self.input_frames_needed = self.resampler.input_frames_next();
        }

        // In place: the remainder moves to the front, and the buffer keeps its capacity.
        self.input_buffer.drain(..consumed);

        &self.output
    }
}

