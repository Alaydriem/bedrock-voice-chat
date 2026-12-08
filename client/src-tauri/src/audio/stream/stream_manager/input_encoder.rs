use super::{AudioFrame, AudioFrameData};
use crate::NetworkPacket;
use crate::audio::recording::{RawRecordingData, RecordingProducer};
use crate::audio::stream::protected_frame_filter::{OutboundDecision, ProtectedFrameFilter};
use crate::audio::{AudioDeviceError, AudioResampling};
use crate::groups::protected::SealGate;
use common::RecordingPlayerData;
use common::structs::packet::{AudioFramePacket, QuicNetworkPacket, QuicNetworkPacketData};
use opus2::Bitrate;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri_plugin_curia::curia;
use tokio::task::JoinHandle;

/// Encodes the capture core's 20 ms frames to Opus and sends them to the network, recording a
/// copy when a recording is running.
pub struct InputEncoder {
    encoder: opus2::Encoder,
    protected: ProtectedFrameFilter,
    // Hard CBR while protected: every frame the same size, so frame lengths say nothing
    // about the speech inside them. VBR otherwise, which is libopus's default.
    constant_bitrate: bool,
    bus: Arc<flume::Sender<NetworkPacket>>,
    recording_producer: Option<Arc<RecordingProducer>>,
    recording_active: Option<Arc<AtomicBool>>,
    current_player_name: String,
    recording_channels: u16,
}

impl InputEncoder {
    pub fn new(
        bus: Arc<flume::Sender<NetworkPacket>>,
        protected_gate: Arc<SealGate>,
        recording_producer: Option<Arc<RecordingProducer>>,
        recording_active: Option<Arc<AtomicBool>>,
        current_player_name: String,
        recording_channels: u16,
    ) -> Result<Self, AudioDeviceError> {
        let mut encoder = opus2::Encoder::new(
            AudioResampling::OPUS_SAMPLE_RATE.into(),
            opus2::Channels::Mono,
            opus2::Application::Voip,
        )
        .map_err(|e| {
            curia::error!("could not create opus encoder", {
                defect: crate::logging::Defect::EncoderInitFailed,
                io: "input",
                error: e.to_string(),
            });
            AudioDeviceError::EncoderInit(e.to_string())
        })?;

        _ = encoder.set_bitrate(Bitrate::Bits(32_000));

        // Lower complexity on mobile for battery/heat savings
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            _ = encoder.set_complexity(7);
        }

        Ok(Self {
            encoder,
            protected: ProtectedFrameFilter::new(protected_gate),
            constant_bitrate: false,
            bus,
            recording_producer,
            recording_active,
            current_player_name,
            recording_channels,
        })
    }

    /// Encodes every frame `frames` delivers until the capture side closes it, or until
    /// `shutdown` is set when the next frame arrives.
    pub fn spawn(
        mut self,
        frames: flume::Receiver<AudioFrame>,
        shutdown: Arc<AtomicBool>,
    ) -> JoinHandle<()> {
        tokio::spawn(async move {
            while let Ok(frame) = frames.recv_async().await {
                if shutdown.load(Ordering::Relaxed) {
                    curia::warn!("input stream QUIC sender received the shutdown signal and is terminating", {
                        io: "input",
                    });
                    break;
                }

                let Some(frame) = frame.f32() else {
                    continue;
                };

                self.send(frame).await;
            }
        })
    }

    async fn send(&mut self, frame: AudioFrameData<f32>) {
        if self.protected.is_protected() != self.constant_bitrate {
            self.constant_bitrate = !self.constant_bitrate;
            if let Err(e) = self.encoder.set_vbr(!self.constant_bitrate) {
                curia::error!("could not switch the encoder's bitrate mode", {
                    io: "input",
                    error: format!("{e:?}"),
                });
            }
        }

        let encoded_data = match self
            .encoder
            .encode_vec_float(&frame.pcm, frame.pcm.len() * 4)
        {
            Ok(s) if s.len() > 3 => s,
            _ => return,
        };

        // Check shared recording flag from RecordingManager
        if let Some(ref flag) = self.recording_active {
            if flag.load(Ordering::SeqCst) {
                if let Some(ref producer) = self.recording_producer {
                    // Use the timestamp from when the frame was captured
                    // This ensures the recording timestamp matches actual capture time
                    let recording_data = RawRecordingData::InputData {
                        absolute_timestamp_ms: Some(frame.captured_at_ms),
                        opus_data: encoded_data.clone(),
                        sample_rate: AudioResampling::OPUS_SAMPLE_RATE,
                        channels: self.recording_channels,
                        emitter: RecordingPlayerData::for_input(
                            self.current_player_name.clone(),
                            // @todo: enrich with spatial data if available in the future
                            // and gain setting
                            None,
                        ),
                    };

                    let _ = producer.try_send(recording_data);
                }
            }
        }

        // Recording above keeps the plaintext: it never leaves this machine.
        let frame = match self.protected.outbound(&encoded_data) {
            OutboundDecision::Plain(opus) => AudioFramePacket::new(opus, None, None),
            OutboundDecision::Sealed(sealed) => {
                AudioFramePacket::new(Vec::new(), None, None).into_sealed(sealed)
            }
            OutboundDecision::Drop => return,
        };

        let packet = NetworkPacket {
            data: QuicNetworkPacket {
                packet_type: common::structs::packet::PacketType::AudioFrame,
                data: QuicNetworkPacketData::AudioFrame(frame),
                // Not a server fan-out, so this envelope carries no sequence.
                ..Default::default()
            },
        };

        if let Err(e) = self.bus.send_async(packet).await {
            curia::error!("sending an audio frame to the QUIC network thread failed", {
                io: "input",
                error: format!("{e:?}"),
            });
        }
    }
}
