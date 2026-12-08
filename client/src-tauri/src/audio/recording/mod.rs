mod directory_size;
pub mod export_run;
mod manager;
mod manifest_store;
pub mod participants;
pub mod renderer;
mod session_sink;
pub mod track_index;
pub mod wal_key;

use common::structs::recording::{
    InputRecordingHeader, OutputRecordingHeader, RecordingHeader, RecordingPlayerData,
    SessionManifest,
};

use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;
use tauri_plugin_curia::curia;
use tokio::sync::oneshot;
use tokio::task::AbortHandle;
use uuid::{NoContext, Timestamp, Uuid};

pub use directory_size::DirectorySize;
pub use export_run::{ExportRun, TrackSink};
pub use manager::RecordingManager;
pub use manifest_store::ManifestStore;
pub use participants::ParticipantIndex;
pub use session_sink::SessionSink;
pub use track_index::TrackIndex;
pub use wal_key::WalKey;

pub type RecordingProducer = flume::Sender<RawRecordingData>;
pub type RecordingConsumer = flume::Receiver<RawRecordingData>;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum RawRecordingData {
    InputData {
        absolute_timestamp_ms: Option<u64>,
        opus_data: Vec<u8>,
        sample_rate: u32,
        channels: u16,
        emitter: RecordingPlayerData,
    },
    OutputData {
        absolute_timestamp_ms: Option<u64>,
        opus_data: Vec<u8>,
        sample_rate: u32,
        channels: u16,
        emitter: RecordingPlayerData,
        listener: RecordingPlayerData,
        is_spatial: bool,
    },
}

/// Core recorder that handles WAL storage and session management
pub struct Recorder {
    jobs: Vec<AbortHandle>,
    shutdown: Arc<AtomicBool>,
    completion_rx: Option<oneshot::Receiver<()>>,
    session_id: String,
    manifest: SessionManifest,
    recording_path: PathBuf,
    recording_consumer: Arc<RecordingConsumer>,
    session_start_timestamp: u64,
    #[allow(unused)]
    app_handle: tauri::AppHandle,
}

impl Recorder {
    pub async fn new(
        current_player: String,
        app_handle: tauri::AppHandle,
        recording_consumer: Arc<RecordingConsumer>,
    ) -> Result<Self, anyhow::Error> {
        let duration = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("Time went backwards");

        let ts = Timestamp::from_unix(NoContext, duration.as_secs(), duration.subsec_nanos());

        let id = Uuid::new_v7(ts);
        let session_id = format!("{}", id);

        let recording_path = app_handle
            .path()
            .app_local_data_dir()?
            .join("recordings")
            .join(&session_id);

        std::fs::create_dir_all(&recording_path)?;

        let start_timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;

        let manifest = SessionManifest {
            session_id: session_id.clone(),
            start_timestamp: start_timestamp.as_millis() as u64,
            end_timestamp: None,
            duration_ms: None,
            emitter_player: current_player.clone(),
            participants: Vec::new(),
            jukebox_participants: Vec::new(),
            created_at: format!("{}", start_timestamp.as_secs()),
            recording_version: Some(common::consts::version::RECORDING_VERSION.to_string()),
            // Named by whoever recorded it, afterwards. A session is not worth naming
            // until it is worth keeping.
            name: None,
        };

        Ok(Self {
            jobs: Vec::new(),
            shutdown: Arc::new(AtomicBool::new(false)),
            completion_rx: None,
            session_id,
            manifest,
            recording_path,
            recording_consumer,
            session_start_timestamp: start_timestamp.as_millis() as u64,
            app_handle,
        })
    }

    async fn start_recording_loop(
        &mut self,
    ) -> Result<(AbortHandle, oneshot::Receiver<()>), anyhow::Error> {
        const BATCH_SIZE: usize = 50;
        const FLUSH_INTERVAL: Duration = Duration::from_millis(500);

        let recording_consumer = self.recording_consumer.clone();
        let shutdown = self.shutdown.clone();
        let recording_path = self.recording_path.clone();
        let mut manifest = self.manifest.clone();
        let session_start_timestamp = self.session_start_timestamp;

        let (completion_tx, completion_rx) = oneshot::channel();

        let handle = tokio::spawn(async move {
            let mut wal = match nano_wal::Wal::new(
                recording_path.join("wal").to_string_lossy().as_ref(),
                nano_wal::WalOptions::default(),
            ) {
                Ok(w) => w,
                Err(e) => {
                    curia::error!("failed to initialize the recording WAL", {
                        defect: crate::logging::Defect::RecordingWalFailed,
                        error: e.to_string(),
                    });
                    return;
                }
            };

            // Write initial manifest
            if let Err(e) = Self::write_manifest(&recording_path, &manifest).await {
                curia::error!("failed to write the initial recording manifest", {
                    defect: crate::logging::Defect::RecordingManifestFailed,
                    error: e.to_string(),
                });
            }

            let mut batch_buffer: Vec<(String, RawRecordingData)> = Vec::new();
            let mut participants = ParticipantIndex::new();
            let mut manifest_dirty = false;

            loop {
                // Check shutdown at start of each iteration
                if shutdown.load(Ordering::SeqCst) {
                    // Drain remaining items from channel
                    while let Ok(mut raw_data) = recording_consumer.try_recv() {
                        // Process and add to batch_buffer (same as normal processing)
                        match &mut raw_data {
                            RawRecordingData::InputData {
                                absolute_timestamp_ms,
                                emitter,
                                ..
                            }
                            | RawRecordingData::OutputData {
                                absolute_timestamp_ms,
                                emitter,
                                ..
                            } => {
                                if let Some(abs_ts) = absolute_timestamp_ms {
                                    *absolute_timestamp_ms =
                                        Some(abs_ts.saturating_sub(session_start_timestamp));
                                }
                                if participants.observe(&emitter.name) {
                                    manifest_dirty = true;
                                }
                            }
                        }
                        let player_key = match &raw_data {
                            RawRecordingData::InputData { emitter, .. } => emitter.name.clone(),
                            RawRecordingData::OutputData { emitter, .. } => emitter.name.clone(),
                        };
                        batch_buffer.push((player_key, raw_data));
                    }
                    // Final flush
                    if !batch_buffer.is_empty() {
                        let _ = Self::flush(&mut wal, &mut batch_buffer).await;
                    }
                    break;
                }

                tokio::select! {
                    raw_recording_data = recording_consumer.recv_async() => {
                        match raw_recording_data {
                            Ok(mut raw_data) => {
                                // Convert absolute timestamp to relative for WAL storage
                                // First packet becomes timestamp 0, all others relative to that
                                match &mut raw_data {
                                    RawRecordingData::InputData { absolute_timestamp_ms, emitter, .. }
                                    | RawRecordingData::OutputData { absolute_timestamp_ms, emitter, .. } => {
                                        if let Some(abs_ts) = absolute_timestamp_ms {
                                            *absolute_timestamp_ms = Some(abs_ts.saturating_sub(session_start_timestamp));
                                        }

                                        // The manifest on disk falls behind the moment a name
                                        // is heard that it does not carry.
                                        if participants.observe(&emitter.name) {
                                            manifest_dirty = true;
                                        }
                                    }
                                }

                                let player_key = match &raw_data {
                                    RawRecordingData::InputData { emitter, .. } => emitter.name.clone(),
                                    RawRecordingData::OutputData { emitter, .. } => emitter.name.clone(),
                                };

                                batch_buffer.push((player_key, raw_data));
                            }
                            Err(_) => continue,
                        }
                    }

                    _ = tokio::time::sleep(FLUSH_INTERVAL) => {
                        if !batch_buffer.is_empty() {
                            if let Err(e) = Self::flush(&mut wal, &mut batch_buffer).await {
                                curia::error!("failed to flush the recording batch on the interval", {
                                    defect: crate::logging::Defect::RecordingWalFailed,
                                    error: format!("{e:?}"),
                                });
                                break;
                            }
                        }

                        // Write manifest if participants changed
                        if manifest_dirty {
                            manifest.participants = participants.players();
                            manifest.jukebox_participants = participants.jukebox();
                            if let Err(e) = Self::write_manifest(&recording_path, &manifest).await {
                                curia::error!("failed to update the recording manifest", {
                                    defect: crate::logging::Defect::RecordingManifestFailed,
                                    error: e.to_string(),
                                });
                            } else {
                                manifest_dirty = false;
                            }
                        }
                    }
                }

                if batch_buffer.len() >= BATCH_SIZE {
                    if let Err(e) = Self::flush(&mut wal, &mut batch_buffer).await {
                        curia::error!("failed to flush a full recording batch", {
                            defect: crate::logging::Defect::RecordingWalFailed,
                            error: format!("{e:?}"),
                        });
                        break;
                    }
                }
            }

            if !batch_buffer.is_empty() {
                if let Err(e) = Self::flush(&mut wal, &mut batch_buffer).await {
                    curia::error!("final recording flush failed", {
                        defect: crate::logging::Defect::RecordingWalFailed,
                        error: format!("{e:?}"),
                    });
                }
            }

            if let Err(e) = wal.sync() {
                curia::error!("final recording WAL sync failed", {
                    defect: crate::logging::Defect::RecordingWalFailed,
                    error: e.to_string(),
                });
            }

            // Update manifest with final timestamp and duration
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;

            manifest.end_timestamp = Some(now);
            manifest.duration_ms = Some(now - manifest.start_timestamp);
            manifest.participants = participants.players();
            manifest.jukebox_participants = participants.jukebox();

            // Write final manifest
            if let Err(e) = Self::write_manifest(&recording_path, &manifest).await {
                curia::error!("failed to write the final recording manifest", {
                    defect: crate::logging::Defect::RecordingManifestFailed,
                    error: e.to_string(),
                });
            }

            curia::info!("recording session fully finalized", {
                session: manifest.session_id.clone(),
            });
            let _ = completion_tx.send(());
        });

        Ok((handle.abort_handle(), completion_rx))
    }

    /// Write session manifest to disk
    async fn write_manifest(
        recording_path: &PathBuf,
        manifest: &SessionManifest,
    ) -> Result<(), anyhow::Error> {
        let manifest_json = serde_json::to_string_pretty(manifest)?;
        tokio::fs::write(recording_path.join("session.json"), manifest_json).await?;
        Ok(())
    }

    /// Flush WAL to disk
    async fn flush(
        wal: &mut nano_wal::Wal,
        batch_buffer: &mut Vec<(String, RawRecordingData)>,
    ) -> Result<(), anyhow::Error> {
        for (player_key, data) in batch_buffer.drain(..) {
            // Create concrete headers with metadata and timestamps
            let header = match &data {
                RawRecordingData::InputData {
                    sample_rate,
                    channels,
                    absolute_timestamp_ms,
                    emitter,
                    ..
                } => RecordingHeader::Input(InputRecordingHeader {
                    sample_rate: *sample_rate,
                    channels: *channels,
                    relative_timestamp_ms: *absolute_timestamp_ms,
                    emitter_metadata: emitter.to_metadata(),
                }),
                RawRecordingData::OutputData {
                    sample_rate,
                    channels,
                    absolute_timestamp_ms,
                    emitter,
                    listener,
                    is_spatial,
                    ..
                } => RecordingHeader::Output(OutputRecordingHeader {
                    sample_rate: *sample_rate,
                    channels: *channels,
                    relative_timestamp_ms: absolute_timestamp_ms.unwrap_or(0),
                    emitter_metadata: emitter.to_metadata(),
                    listener_metadata: listener.to_metadata(),
                    is_spatial: *is_spatial,
                }),
            };

            let header_bytes = postcard::to_allocvec(&header)?;

            // Content is just the Opus data
            let content = match data {
                RawRecordingData::InputData { opus_data, .. } => opus_data,
                RawRecordingData::OutputData { opus_data, .. } => opus_data,
            };

            wal.append_entry(
                &player_key,
                Some(header_bytes.into()),
                content.into(),
                false,
            )?;
        }
        wal.sync()?;
        Ok(())
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }
}

impl common::traits::StreamTrait for Recorder {
    async fn metadata(
        &mut self,
        _metadata: common::structs::audio::StreamMetadata,
    ) -> Result<(), anyhow::Error> {
        Ok(())
    }

    async fn start(&mut self) -> Result<(), anyhow::Error> {
        self.shutdown.store(false, Ordering::SeqCst);

        let (handle, completion_rx) = self.start_recording_loop().await?;
        self.jobs.push(handle);
        self.completion_rx = Some(completion_rx);

        curia::info!("recording session started", {
            session: self.session_id.clone(),
        });
        Ok(())
    }

    async fn stop(&mut self) -> Result<(), anyhow::Error> {
        // 1. Signal shutdown
        self.shutdown.store(true, Ordering::SeqCst);

        // 2. Wait for completion with timeout
        if let Some(rx) = self.completion_rx.take() {
            match tokio::time::timeout(Duration::from_secs(5), rx).await {
                Ok(Ok(())) => curia::info!("recording loop completed gracefully"),
                Ok(Err(_)) => curia::warn!("recording completion channel dropped"),
                Err(_) => {
                    curia::warn!("recording loop did not complete within the 5s timeout");
                    // Force abort as fallback
                    for job in &self.jobs {
                        job.abort();
                    }
                }
            }
        }

        curia::info!("recording session stopped", {
            session: self.session_id.clone(),
        });
        self.jobs.clear();
        Ok(())
    }

    fn is_stopped(&self) -> bool {
        self.jobs.is_empty()
    }
}
