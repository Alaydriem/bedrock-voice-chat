use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use common::curia;
use common::structs::analytics::posthog::CaptureEvent;
use common::telemetry::{NodeHash, PosthogTransport};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::{RegistryEvent, RegistryEventProperties, RegistryUsageCounters};
use crate::config::TelemetryConfig;

type Capture = CaptureEvent<RegistryEventProperties>;

// Where captured events go.
enum Sink {
    // No telemetry block: nothing is captured.
    Off,
    PostHog(mpsc::Sender<Capture>),
    // Kept in memory, for tests that read what would have been sent.
    Recording(Mutex<Vec<Capture>>),
}

/// The registry's reports to PostHog: one event per request it answers, and its own usage.
///
/// Recording never waits: an event that does not fit the queue is dropped, so a slow or
/// unreachable PostHog never delays a frame.
pub struct RegistryTelemetry {
    sink: Sink,
    registry_id: String,
    usage: Arc<RegistryUsageCounters>,
}

impl RegistryTelemetry {
    const QUEUE: usize = 1024;
    const FLUSH_INTERVAL: Duration = Duration::from_secs(10);
    const BATCH_MAX: usize = 100;

    /// Starts the sender when `config` is set. `registry_node_id` is this registry's own
    /// node id; its hash identifies the registry's aggregate events.
    pub fn new_shared(
        config: Option<&TelemetryConfig>,
        registry_node_id: &str,
    ) -> (Arc<Self>, Option<JoinHandle<()>>) {
        let registry_id = Self::registry_id(registry_node_id);
        let Some(config) = config.filter(|config| !config.posthog_key.trim().is_empty()) else {
            curia::info!("Registry telemetry disabled: no telemetry block or no key");
            return (Self::assemble(Sink::Off, registry_id), None);
        };

        let (sender, receiver) = mpsc::channel(Self::QUEUE);
        let transport = PosthogTransport::new(config.host.clone(), config.posthog_key.clone());
        let handle = tokio::spawn(Self::drain(transport, receiver));
        curia::info!("Registry telemetry enabled");
        (Self::assemble(Sink::PostHog(sender), registry_id), Some(handle))
    }

    /// Captures into memory instead of sending.
    pub fn new_recording() -> Arc<Self> {
        Self::assemble(Sink::Recording(Mutex::new(Vec::new())), Self::registry_id("recording"))
    }

    /// A sender whose queue holds `capacity` events and is never drained, to show that a
    /// full queue drops events rather than waiting.
    pub fn new_stalled(capacity: usize) -> (Arc<Self>, mpsc::Receiver<Capture>) {
        let (sender, receiver) = mpsc::channel(capacity.max(1));
        (Self::assemble(Sink::PostHog(sender), Self::registry_id("stalled")), receiver)
    }

    fn assemble(sink: Sink, registry_id: String) -> Arc<Self> {
        let usage = RegistryUsageCounters::new_shared();
        usage.set_enabled(!matches!(sink, Sink::Off));
        Arc::new(Self { sink, registry_id, usage })
    }

    /// Everything captured so far, when recording.
    pub fn recorded(&self) -> Vec<Capture> {
        match &self.sink {
            Sink::Recording(events) => events.lock().map(|events| events.clone()).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        !matches!(self.sink, Sink::Off)
    }

    /// An event about the node `node_id` (the iroh `PublicKey::to_string()` form).
    pub fn record(&self, node_id: &str, event: RegistryEvent) {
        if !self.is_enabled() {
            return;
        }
        self.push(self.capture(NodeHash::of(node_id), &event));
    }

    pub fn capture(&self, distinct_id: String, event: &RegistryEvent) -> Capture {
        CaptureEvent {
            event: event.name().to_string(),
            distinct_id,
            timestamp: Utc::now(),
            properties: Self::properties(event),
        }
    }

    fn properties(event: &RegistryEvent) -> RegistryEventProperties {
        let mut properties = RegistryEventProperties {
            process_person_profile: false,
            registry_version: env!("CARGO_PKG_VERSION"),
            ..Default::default()
        };
        match event {
            RegistryEvent::Enrolled { outcome } => {
                properties.outcome = Some(outcome.as_str().to_string());
                properties.refuse_reason = outcome.refuse_reason();
            }
            RegistryEvent::PlayPreflight { outcome_kind, address_declared, address_family, refuse_reason } => {
                properties.outcome = Some(outcome_kind.to_string());
                properties.address_declared = Some(*address_declared);
                properties.address_family = Some(address_family);
                properties.refuse_reason = refuse_reason.map(|reason| format!("{reason:?}"));
            }
            RegistryEvent::PlayNameClaimed { outcome, claim } => {
                properties.outcome = Some(outcome.as_str().to_string());
                properties.refuse_reason = outcome.refuse_reason();
                properties.claim = *claim;
            }
            RegistryEvent::PlayCertificateIssued { outcome, issue } => {
                properties.outcome = Some(outcome.as_str().to_string());
                properties.refuse_reason = outcome.refuse_reason();
                properties.issue = *issue;
            }
            RegistryEvent::Usage(usage) => properties.usage = Some(usage.clone()),
            RegistryEvent::Snapshot(snapshot) => properties.snapshot = Some(snapshot.clone()),
        }
        properties
    }

    /// An event about the registry itself, under the registry's own id.
    pub fn record_aggregate(&self, event: RegistryEvent) {
        if !self.is_enabled() {
            return;
        }
        self.push(self.capture(self.registry_id.clone(), &event));
    }

    /// The counters the request paths increment, read by the report task.
    pub fn usage(&self) -> Arc<RegistryUsageCounters> {
        self.usage.clone()
    }

    fn push(&self, capture: Capture) {
        match &self.sink {
            Sink::Off => {}
            Sink::PostHog(sender) => {
                if sender.try_send(capture).is_err() {
                    curia::debug!("Registry telemetry queue full; an event was dropped");
                }
            }
            Sink::Recording(events) => {
                if let Ok(mut events) = events.lock() {
                    events.push(capture);
                }
            }
        }
    }

    fn registry_id(registry_node_id: &str) -> String {
        format!("registry:{}", NodeHash::of(registry_node_id))
    }

    // Sends what has queued every flush interval, or sooner once a batch is full. Ends when
    // every sender is gone, after a last send.
    async fn drain(transport: PosthogTransport, mut receiver: mpsc::Receiver<Capture>) {
        let mut buffer = Vec::new();
        let mut tick = tokio::time::interval(Self::FLUSH_INTERVAL);
        loop {
            tokio::select! {
                received = receiver.recv() => match received {
                    Some(capture) => {
                        buffer.push(capture);
                        if buffer.len() >= Self::BATCH_MAX {
                            transport.send(std::mem::take(&mut buffer)).await;
                        }
                    }
                    None => break,
                },
                _ = tick.tick() => {
                    if !buffer.is_empty() {
                        transport.send(std::mem::take(&mut buffer)).await;
                    }
                }
            }
        }
        if !buffer.is_empty() {
            transport.send(buffer).await;
        }
    }
}
