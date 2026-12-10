use crate::NetworkPacket;
use crate::network::stream::link::DatagramLink;
use bytes::Bytes;
use common::response::api::config::ProtocolCompatibility;
use common::structs::packet::{DebugPacket, QuicNetworkPacket};
use std::collections::HashSet;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tauri::Emitter;
use tauri_plugin_curia::curia;
use tokio::{task::AbortHandle, time::Instant};

use common::consts::version::PROTOCOL_VERSION as CLIENT_VERSION;

/// The OutputStream consumes PCM NetworkPackets from the AudioStreamManager::InputStream
/// Then sends it to the server
pub(crate) struct OutputStream {
    pub bus: Arc<flume::Receiver<NetworkPacket>>,
    /// This connection's canonical identity. Reported in the opening Debug packet only —
    /// every other packet leaves here unattributed, because the server takes the sender
    /// from the certificate rather than from anything written here.
    pub identity: String,
    pub link: Option<DatagramLink>,
    jobs: Vec<AbortHandle>,
    shutdown: Arc<AtomicBool>,
    app_handle: tauri::AppHandle,
    transport_stats: Arc<crate::diagnostics::TransportStats>,
    /// The server's protocol, when `/api/config` reported it. Packet types its minor
    /// cannot decode are not sent; `None` sends everything.
    server: Option<ProtocolCompatibility>,
}

impl common::traits::StreamTrait for OutputStream {
    async fn metadata(
        &mut self,
        _metadata: common::structs::audio::StreamMetadata,
    ) -> Result<(), anyhow::Error> {
        Ok(())
    }

    async fn stop(&mut self) -> Result<(), anyhow::Error> {
        _ = self.shutdown.store(true, Ordering::Relaxed);

        // Then hard terminate them
        for job in &self.jobs {
            job.abort();
        }

        self.jobs = vec![];
        Ok(())
    }

    fn is_stopped(&self) -> bool {
        self.jobs.len() == 0
    }

    #[tracing::instrument(skip(self))]
    async fn start(&mut self) -> Result<(), anyhow::Error> {
        _ = self.shutdown.store(false, Ordering::Relaxed);

        let mut jobs = vec![];
        let rx = self.bus.clone();
        let link = self.link.clone().unwrap();
        let identity = self.identity.clone();
        let app_handle = self.app_handle.clone();
        let transport_stats = self.transport_stats.clone();
        let server = self.server.clone();

        let shutdown = self.shutdown.clone();
        jobs.push(tokio::spawn(async move {

            // Send a DEBUG Packet to initialize the stream on the server
            let debug_packet = QuicNetworkPacket {
                packet_type: common::structs::packet::PacketType::Debug,
                data: common::structs::packet::QuicNetworkPacketData::Debug(
                    DebugPacket {
                        version: CLIENT_VERSION.to_string(),
                        timestamp: Instant::now().elapsed().as_millis() as u64,
                    }
                ),
                // Client-to-server, not a server fan-out, so this envelope carries no sequence.
                ..Default::default()
            };

            match debug_packet.to_datagram() {
                Ok(bytes) => {
                    curia::info!("sent debug packet to server");
                    let payload = Bytes::from(bytes);
                    if let Err(e) = link.send(payload.clone()) {
                        curia::error!("debug datagram send error", {
                            error: format!("{e:?}"),
                        });
                    }
                }
                Err(e) => {
                    curia::error!("failed to serialize the DEBUG packet", {
                        error: format!("{e:?}"),
                    });
                }
            }

            let mut error_count = 0;
            let mut withheld: HashSet<String> = HashSet::new();
            #[allow(irrefutable_let_patterns)]
            while let packet = rx.recv_async().await {
                match packet {
                    Ok(network_packet) => {
                        if shutdown.load(Ordering::Relaxed) {
                            curia::info!("network stream output handler stopped");
                            break;
                        }

                        let quic_network_packet = network_packet.data;

                        if let Some(server) = &server
                            && !server.server_reads(&quic_network_packet.packet_type)
                        {
                            let packet_type = format!("{:?}", quic_network_packet.packet_type);
                            if withheld.insert(packet_type.clone()) {
                                curia::debug!("dropping a packet type the server cannot read", {
                                    packet_type: packet_type,
                                    server_version: server.server_version.clone(),
                                });
                            }
                            continue;
                        }

                        // Send immediately for real-time performance
                        match quic_network_packet.to_datagram() {
                            Ok(bytes) => {
                                let payload = Bytes::from(bytes);
                                let send_res = link.send(payload.clone());
                                if let Err(e) = send_res {
                                    transport_stats.record_send_error();
                                    error_count += 1;
                                    if error_count == 100 {
                                        _ = app_handle.emit(crate::events::event::notification::EVENT_NOTIFICATION, crate::events::event::notification::Notification::new(
                                            "High Network Datagram Errors!".to_string(),
                                            "BVC is currently having difficulties connecting to the server. Audio packets may be delayed or out of sync. A restart is recommended.".to_string(),
                                            Some("error".to_string()),
                                            Some(e.to_string()),
                                            None,
                                            None
                                        ));
                                    }
                                } else {
                                    error_count = 0;
                                    transport_stats.record_sent();
                                    if quic_network_packet.packet_type
                                        == common::structs::packet::PacketType::AudioFrame
                                    {
                                        transport_stats.record_frame_sent();
                                    }
                                }
                            }
                            Err(e) => {
                                curia::error!("failed to serialize an outbound packet", {
                                    error: e.to_string(),
                                });
                            }
                        }
                    }
                    Err(e) => {
                        curia::error!("outbound QuicNetworkPacket was not valid", {
                            error: e.to_string(),
                        });
                    }
                }
            }

            // No stream close; connection closed elsewhere if needed
        }));

        self.jobs = jobs.iter().map(|handle| handle.abort_handle()).collect();

        Ok(())
    }
}

impl OutputStream {
    pub fn new(
        consumer: Arc<flume::Receiver<NetworkPacket>>,
        identity: String,
        link: Option<DatagramLink>,
        app_handle: tauri::AppHandle,
        transport_stats: Arc<crate::diagnostics::TransportStats>,
        server: Option<ProtocolCompatibility>,
    ) -> Self {
        Self {
            bus: consumer.clone(),
            identity,
            link,
            jobs: vec![],
            shutdown: Arc::new(AtomicBool::new(false)),
            app_handle: app_handle.clone(),
            transport_stats,
            server,
        }
    }
}
