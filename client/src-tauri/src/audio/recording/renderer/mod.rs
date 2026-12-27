mod bwav;
pub mod mixer;
pub mod mp4;
pub mod naming;
pub mod settings_provenance;
pub mod spatial_render_settings;
pub mod spatial_source;
mod stream;

pub use bwav::{BwavRenderError, TimeReference};
pub use mixer::TrackMixer;
pub use naming::ExportNaming;
pub use settings_provenance::SettingsProvenance;
pub use spatial_render_settings::SpatialRenderSettings;
pub use spatial_source::SpatialSource;
pub use stream::mixed::MixedPcmTrack;

mod decoded_frame;
mod session_info;
mod wal_entry;

pub use decoded_frame::DecodedAudioFrame;
pub use session_info::SessionInfo;
pub use wal_entry::WalEntry;

use async_trait::async_trait;
use common::structs::AudioFormat;
use common::structs::recording::{RecordingHeader, RecordingTrack};
use std::fs;
use tauri_plugin_curia::curia;
use std::path::Path;

use crate::audio::spatial::SpatialResolver;

use crate::audio::recording::renderer::{
    bwav::BwavRenderer,
    mp4::Mp4Renderer,
    stream::{
        mixed::MixedOpusStream,
        opus::{OpusChunk, OpusPacketStream, OpusStreamInfo},
        pcm::{PcmChunk, PcmStream},
    },
};

/// Extension trait for AudioFormat that provides rendering capabilities
#[async_trait]
pub trait AudioFormatRenderer {
    /// Render audio from a session to the specified output path
    async fn render(
        &self,
        session_path: &Path,
        player_name: &str,
        output_path: &Path,
    ) -> Result<(), anyhow::Error>;

    /// One output file from one or more WAL keys. A single key is the path everything
    /// took before the jukebox needed several.
    ///
    /// A spatial render sends every track down the mixing path, single key or not: placing a
    /// voice needs its samples, and the flat path never decodes them.
    async fn render_track(
        &self,
        session_path: &Path,
        track: &RecordingTrack,
        output_path: &Path,
        spatial: Option<&SpatialRenderSettings>,
    ) -> Result<(), anyhow::Error>;
}

#[async_trait]
impl AudioFormatRenderer for AudioFormat {
    #[tracing::instrument(skip(session_path, player_name, output_path), fields(format = ?self))]
    async fn render(
        &self,
        session_path: &Path,
        player_name: &str,
        output_path: &Path,
    ) -> Result<(), anyhow::Error> {
        match self {
            AudioFormat::Bwav => {
                BwavRenderer::new()
                    .render(session_path, player_name, output_path)
                    .await
            }
            AudioFormat::Mp4Opus => {
                Mp4Renderer::new()
                    .render(session_path, player_name, output_path)
                    .await
            }
        }
    }

    async fn render_track(
        &self,
        session_path: &Path,
        track: &RecordingTrack,
        output_path: &Path,
        spatial: Option<&SpatialRenderSettings>,
    ) -> Result<(), anyhow::Error> {
        let keys = track.keys.as_slice();

        if keys.is_empty() {
            return Err(anyhow::anyhow!(
                "a track with no keys behind it has nothing to render"
            ));
        }

        if let Some(settings) = spatial {
            let resolver = SpatialResolver::new(settings.clone());
            let positioned = MixedPcmTrack::spatial(session_path, keys, &resolver)?;

            return match self {
                AudioFormat::Bwav => {
                    BwavRenderer::new().write_samples(&positioned, &track.display, output_path)
                }
                AudioFormat::Mp4Opus => {
                    let stream = MixedOpusStream::from_track(&positioned)?;
                    let info = stream.info().clone();
                    Mp4Renderer::new().mux(stream, info, output_path)
                }
            };
        }

        match keys {
            // The path everything took before the jukebox needed several, kept whole so
            // the common case does not pay a decode and a re-encode for the rare one.
            [single] => self.render(session_path, single, output_path).await,
            many => match self {
                AudioFormat::Bwav => {
                    let mixed = MixedPcmTrack::new(session_path, many)?;
                    BwavRenderer::new().write_samples(&mixed, &track.display, output_path)
                }
                AudioFormat::Mp4Opus => {
                    let stream = MixedOpusStream::new(session_path, many)?;
                    let info = stream.info().clone();
                    Mp4Renderer::new().mux(stream, info, output_path)
                }
            },
        }
    }
}

/// Trait for rendering audio from WAL recordings to various file formats
#[async_trait]
pub trait AudioRenderer {
    async fn render(
        &mut self,
        session_path: &Path,
        player_name: &str,
        output_path: &Path,
    ) -> Result<(), anyhow::Error>;

    fn file_extension(&self) -> &str;
}

/// WAL audio reader that decodes Opus frames and handles silence gaps
pub struct WalAudioReader {
    entries: Vec<WalEntry>,
    current_index: usize,
    decoder: Option<opus2::Decoder>,
    decoder_config: Option<(u32, u16)>,
    session_info: SessionInfo,
}

impl WalAudioReader {
    pub fn new(session_path: &Path, player_name: &str) -> Result<Self, anyhow::Error> {
        let session_info = SessionInfo::load(session_path)?;

        let wal_path = session_path.join("wal");
        let mut entries = Self::read_entries_with_headers(&wal_path, player_name)?;

        entries.sort_by_key(|e| e.relative_timestamp_ms);
        Ok(Self {
            entries,
            current_index: 0,
            decoder: None,
            decoder_config: None,
            session_info,
        })
    }

    /// Get the next raw WAL entry without decoding
    pub fn next_raw_entry(&mut self) -> Option<&WalEntry> {
        if self.current_index >= self.entries.len() {
            return None;
        }

        let entry = &self.entries[self.current_index];
        self.current_index += 1;
        Some(entry)
    }

    /// Peek at the next raw WAL entry without advancing
    pub fn peek_raw_entry(&self) -> Option<&WalEntry> {
        self.entries.get(self.current_index)
    }

    /// Reset the reader to the beginning
    pub fn reset(&mut self) {
        self.current_index = 0;
        self.decoder = None;
        self.decoder_config = None;
    }

    /// Get the next decoded audio frame, inserting silence if needed
    pub fn next_frame(&mut self) -> Result<Option<DecodedAudioFrame>, anyhow::Error> {
        if self.current_index >= self.entries.len() {
            return Ok(None);
        }

        let entry = &self.entries[self.current_index];
        self.current_index += 1;

        let sample_rate = entry.header.sample_rate();
        let channels = entry.header.channels();

        let needs_new_decoder = match self.decoder_config {
            None => true,
            Some((current_rate, current_channels)) => {
                current_rate != sample_rate || current_channels != channels
            }
        };

        if needs_new_decoder {
            self.decoder = Some(opus2::Decoder::new(
                sample_rate,
                if channels == 1 {
                    opus2::Channels::Mono
                } else {
                    opus2::Channels::Stereo
                },
            )?);
            self.decoder_config = Some((sample_rate, channels));
        }

        let max_frame_size = ((sample_rate as usize * 120) / 1000) * channels as usize;
        let mut pcm_data = vec![0.0f32; max_frame_size];

        let decoded_samples = self
            .decoder
            .as_mut()
            .expect("Decoder should be initialized")
            .decode_float(&entry.opus_data, &mut pcm_data, false)?;

        pcm_data.truncate(decoded_samples * channels as usize);

        Ok(Some(DecodedAudioFrame {
            pcm_data,
            sample_rate,
            channels,
            relative_timestamp_ms: entry.relative_timestamp_ms,
        }))
    }

    pub fn calculate_silence_before_next(&self) -> Option<usize> {
        const OPUS_FRAME_MS: u64 = 20;
        // 0-39 ms apart counts as consecutive packets
        const NETWORK_JITTER_TOLERANCE_MS: u64 = 39;

        if self.current_index == 0 || self.current_index >= self.entries.len() {
            return None;
        }

        let prev_entry = &self.entries[self.current_index - 1];
        let next_entry = &self.entries[self.current_index];

        let time_gap_ms = next_entry
            .relative_timestamp_ms
            .saturating_sub(prev_entry.relative_timestamp_ms)
            .saturating_sub(OPUS_FRAME_MS);

        if time_gap_ms <= NETWORK_JITTER_TOLERANCE_MS {
            return None;
        }
        let sample_rate = next_entry.header.sample_rate() as u64;
        let channels = next_entry.header.channels() as usize;

        let silence_samples = match time_gap_ms
            .checked_mul(sample_rate)
            .and_then(|v| v.checked_div(1000))
            .and_then(|v| v.checked_mul(channels as u64))
        {
            Some(samples) if samples <= usize::MAX as u64 => samples as usize,
            _ => {
                curia::error!("overflow calculating silence", {
                    gap_ms: time_gap_ms,
                    sample_rate: sample_rate,
                    channels: channels,
                });
                return None;
            }
        };

        Some(silence_samples)
    }

    pub fn session_info(&self) -> &SessionInfo {
        &self.session_info
    }

    /// Get total number of entries
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Read WAL entries with headers by parsing segment files directly
    fn read_entries_with_headers(
        wal_path: &Path,
        player_name: &str,
    ) -> Result<Vec<WalEntry>, anyhow::Error> {
        const NANO_REC_SIGNATURE: [u8; 6] = *b"NANORC";
        const MAX_HEADER_SIZE: usize = 1024;
        const MAX_CONTENT_SIZE: usize = 50 * 1024;
        let mut entries = Vec::new();

        curia::debug!("reading the WAL directory", {
            path: wal_path.display().to_string(),
        });
        let dir_entries = fs::read_dir(wal_path)?;
        let mut segment_files = Vec::new();

        for entry in dir_entries.flatten() {
            if let Some(filename) = entry.file_name().to_str() {
                if crate::audio::recording::WalKey::matches(filename, player_name) {
                    segment_files.push(entry.path());
                }
            }
        }

        segment_files.sort();

        for file_path in segment_files {
            curia::info!("parsing WAL file", {
                path: file_path.display().to_string(),
            });

            let file_bytes = std::fs::read(&file_path)?;
            // Each WAL record is at minimum 16 bytes (6 signature + 2 header_len + 8 content_len),
            // so this limit scales with file size and can never be exceeded by valid data
            let max_records = file_bytes.len() / 16;
            let mut pos = 0;

            const MAX_HEADER_SEARCH_BYTES: usize = 4096;
            let search_limit =
                pos + MAX_HEADER_SEARCH_BYTES.min(file_bytes.len().saturating_sub(6));

            while pos + 6 <= search_limit {
                if &file_bytes[pos..pos + 6] == NANO_REC_SIGNATURE {
                    break;
                }
                pos += 1;
            }

            // If signature not found in first 4KB, skip this file
            if pos + 6 > search_limit {
                curia::warn!("could not find NANO_REC_SIGNATURE; skipping the file", {
                    path: file_path.display().to_string(),
                });
                continue;
            }

            let mut records_parsed = 0;
            while pos + 6 <= file_bytes.len() && records_parsed < max_records {
                if &file_bytes[pos..pos + 6] != NANO_REC_SIGNATURE {
                    break;
                }
                pos += 6;

                // Read header length (2 bytes)
                if pos + 2 > file_bytes.len() {
                    break;
                }
                let header_len =
                    u16::from_le_bytes([file_bytes[pos], file_bytes[pos + 1]]) as usize;
                pos += 2;

                // Validate header length
                if header_len > MAX_HEADER_SIZE {
                    curia::warn!("invalid header_len; stopping parse", {
                        header_len: header_len,
                        path: file_path.display().to_string(),
                    });
                    break;
                }

                if pos + header_len > file_bytes.len() {
                    break;
                }
                let header_bytes = &file_bytes[pos..pos + header_len];
                pos += header_len;

                if pos + 8 > file_bytes.len() {
                    break;
                }
                let content_len = u64::from_le_bytes([
                    file_bytes[pos],
                    file_bytes[pos + 1],
                    file_bytes[pos + 2],
                    file_bytes[pos + 3],
                    file_bytes[pos + 4],
                    file_bytes[pos + 5],
                    file_bytes[pos + 6],
                    file_bytes[pos + 7],
                ]) as usize;
                pos += 8;

                if content_len > MAX_CONTENT_SIZE {
                    curia::warn!("invalid content_len; stopping parse", {
                        content_len: content_len,
                        path: file_path.display().to_string(),
                    });
                    break;
                }

                if pos + content_len > file_bytes.len() {
                    break;
                }
                let content = file_bytes[pos..pos + content_len].to_vec();
                pos += content_len;

                if !header_bytes.is_empty() {
                    match RecordingHeader::from_bytes(header_bytes) {
                        Ok(header) => {
                            let relative_timestamp_ms = match &header {
                                RecordingHeader::Input(h) => h.relative_timestamp_ms.unwrap_or(0),
                                RecordingHeader::Output(h) => h.relative_timestamp_ms,
                            };

                            entries.push(WalEntry {
                                header,
                                opus_data: content,
                                relative_timestamp_ms,
                            });
                        }
                        Err(e) => {
                            curia::warn!("failed to parse a WAL record header", {
                                header_len: header_bytes.len(),
                                error: format!("{e:?}"),
                            });
                        }
                    }
                }

                records_parsed += 1;
            }

            if records_parsed >= max_records {
                curia::warn!("hit the max_records limit; stopping parse", {
                    path: file_path.display().to_string(),
                });
            }

            curia::info!("parsed WAL records", {
                records: records_parsed,
                path: file_path.display().to_string(),
            });
        }

        Ok(entries)
    }
}
