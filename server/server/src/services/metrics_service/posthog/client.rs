use std::time::Duration;

use common::structs::analytics::posthog::{BatchRequest, CaptureEvent};
use common::telemetry::PosthogTransport;
use tokio::sync::mpsc::Receiver;
use tokio::time::interval;
use tokio_util::sync::CancellationToken;

use crate::services::metrics_service::event::TelemetryEvent;
use crate::services::metrics_service::host_kind::HostKind;
use crate::services::metrics_service::posthog::properties::EventProperties;

const FLUSH_INTERVAL_SECS: u64 = 10;
const BATCH_MAX_EVENTS: usize = 100;

pub struct PosthogClient {
    transport: PosthogTransport,
    api_key: String,
    distinct_id: String,
    version: String,
    hostname_sha: String,
    host_kind: HostKind,
    play: bool,
}

impl PosthogClient {
    pub fn new(
        host: String,
        api_key: String,
        distinct_id: String,
        version: String,
        hostname_sha: String,
        host_kind: HostKind,
        play: bool,
    ) -> Self {
        Self {
            transport: PosthogTransport::new(host, api_key.clone()),
            api_key,
            distinct_id,
            version,
            hostname_sha,
            host_kind,
            play,
        }
    }

    fn properties_for(&self, event: &TelemetryEvent) -> EventProperties {
        let mut props = EventProperties {
            server_id: self.distinct_id.clone(),
            server_version: self.version.clone(),
            host: self.host_kind.as_str(),
            hostname_sha: Some(self.hostname_sha.clone()).filter(|h| !h.is_empty()),
            session_duration_secs: None,
            time_since_disconnect_secs: None,
            stop_reason: None,
            uptime_secs: None,
            heartbeat: None,
            host_capability: None,
            play: None,
            play_node: None,
        };
        match event {
            TelemetryEvent::ServerStarted { .. } | TelemetryEvent::FirstSeen { .. } => {
                props.play = Some(self.play);
            }
            TelemetryEvent::PlayNameReceived { play_node, .. } => {
                props.play_node = Some(play_node.clone());
            }
            TelemetryEvent::PlayerDisconnected { duration_secs, .. } => {
                props.session_duration_secs = Some(*duration_secs);
            }
            TelemetryEvent::Heartbeat { snapshot, .. } => {
                props.heartbeat = Some(snapshot.clone());
                props.play = Some(self.play);
            }
            TelemetryEvent::PlayerReconnected {
                time_since_disconnect_secs,
                ..
            } => {
                props.time_since_disconnect_secs = Some(*time_since_disconnect_secs);
            }
            TelemetryEvent::Stopped {
                uptime_secs,
                stop_reason,
                ..
            } => {
                props.uptime_secs = Some(*uptime_secs);
                props.stop_reason = Some(stop_reason);
            }
            TelemetryEvent::ModHostCapability { report, .. } => {
                props.host_capability = Some(report.clone());
            }
            _ => {}
        }
        props
    }

    pub fn build_batch(&self, events: &[TelemetryEvent]) -> BatchRequest<EventProperties> {
        let batch = events
            .iter()
            .map(|e| CaptureEvent {
                event: e.name().to_string(),
                distinct_id: self.distinct_id.clone(),
                timestamp: e.at(),
                properties: self.properties_for(e),
            })
            .collect();

        BatchRequest {
            api_key: self.api_key.clone(),
            batch,
        }
    }

    /// Drains events until the channel closes or `shutdown` is cancelled, batching
    /// on an interval. A final flush runs on either exit so shutdown loses nothing.
    pub async fn run(self, mut rx: Receiver<TelemetryEvent>, shutdown: CancellationToken) {
        let mut buffer: Vec<TelemetryEvent> = Vec::new();
        let mut tick = interval(Duration::from_secs(FLUSH_INTERVAL_SECS));

        loop {
            tokio::select! {
                maybe = rx.recv() => {
                    match maybe {
                        Some(event) => {
                            buffer.push(event);
                            if buffer.len() >= BATCH_MAX_EVENTS {
                                self.flush(&mut buffer).await;
                            }
                        }
                        None => break,
                    }
                }
                _ = tick.tick() => self.flush(&mut buffer).await,
                _ = shutdown.cancelled() => break,
            }
        }

        // Cancellation races the receive arm, so events already queued must be
        // collected before the final flush. `record_stopped` sends immediately
        // before cancelling the token, which puts Server::Stopped in the channel
        // rather than the buffer every time — without this drain `select!` would
        // discard it about half the time, and a graceful shutdown that emits no
        // Server::Stopped is indistinguishable downstream from a crash.
        rx.close();
        while let Ok(event) = rx.try_recv() {
            buffer.push(event);
        }

        self.flush(&mut buffer).await;
    }

    async fn flush(&self, buffer: &mut Vec<TelemetryEvent>) {
        if buffer.is_empty() {
            return;
        }
        let batch = self.build_batch(buffer);
        self.transport.send(batch.batch).await;
        buffer.clear();
    }
}
