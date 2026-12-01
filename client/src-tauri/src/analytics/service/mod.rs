use crate::analytics::AnalyticsLevel;
use crate::analytics::AnalyticsProvider;
use crate::analytics::AnalyticsProviderType;
use crate::analytics::KnownIdentifiers;
use crate::analytics::PlatformId;
use crate::analytics::SessionContext;
use crate::analytics::dtos::QueuedEvent;
use crate::analytics::sentry::Scrubber;
use crate::logging::Telemetry;
use chrono::Utc;
use common::structs::game::Game;
use common::structs::{AnalyticsEvent, AnalyticsEventData};
use futures_util::future::join_all;
use std::sync::Arc;
use tauri_plugin_curia::curia;
mod context;

use context::AnalyticsContext;

pub struct AnalyticsService {
    providers: Vec<AnalyticsProviderType>,
    queue: parking_lot::Mutex<Vec<QueuedEvent>>,
    context: parking_lot::RwLock<AnalyticsContext>,
    telemetry: Arc<Telemetry>,
    platform_id: Arc<PlatformId>,
    session: Arc<SessionContext>,
    known: Arc<KnownIdentifiers>,
    scrubber: Scrubber,
}

impl AnalyticsService {
    // Event properties holding a server address; sent as `{key}_ref`.
    const ADDRESS_PROPERTIES: &'static [&'static str] = &["server", "host", "target_host"];

    pub fn new(
        telemetry: Arc<Telemetry>,
        platform_id: Arc<PlatformId>,
        session: Arc<SessionContext>,
        known: Arc<KnownIdentifiers>,
    ) -> Self {
        let scrubber = Scrubber::new(known.pseudonym().clone(), known.clone());
        Self {
            providers: Vec::new(),
            queue: parking_lot::Mutex::new(Vec::new()),
            context: parking_lot::RwLock::new(AnalyticsContext::default()),
            telemetry,
            platform_id,
            session,
            known,
            scrubber,
        }
    }

    // PostHog properties are free-form: address properties become references and every other
    // string is scrubbed, as Sentry text is.
    fn sanitize(&self, mut data: AnalyticsEventData) -> AnalyticsEventData {
        let properties = std::mem::take(&mut data.properties);
        for (key, value) in properties {
            match value {
                serde_json::Value::String(address)
                    if Self::ADDRESS_PROPERTIES.contains(&key.as_str()) =>
                {
                    let reference = self.known.register_server(&address);
                    data.properties
                        .insert(format!("{key}_ref"), serde_json::Value::String(reference));
                }
                serde_json::Value::String(text) => {
                    let scrubbed = self.scrubber.scrub(&text).text;
                    data.properties.insert(key, serde_json::Value::String(scrubbed));
                }
                other => {
                    data.properties.insert(key, other);
                }
            }
        }
        data
    }

    /// The reference sent in place of a server address, e.g. in a `ServerChanged` event.
    pub fn server_reference(&self, address: &str) -> String {
        self.known.register_server(address)
    }

    pub fn add_provider(&mut self, provider: AnalyticsProviderType) {
        self.providers.push(provider);
    }

    // Written to `SessionContext`, which every Sentry and PostHog event reads, rather than to
    // a Sentry scope, which only the calling thread would see.
    pub fn set_connected_server(&self, server: Option<String>) {
        if let Some(address) = server.as_deref() {
            self.known.register_server(address);
        }
        self.session.set_server(server.as_deref());
        self.context.write().connected_server = server;
    }

    /// The raw address of the connected server, if any. Local only.
    pub fn connected_server(&self) -> Option<String> {
        self.context.read().connected_server.clone()
    }

    pub fn clear_connected_server(&self) {
        self.set_connected_server(None);
    }

    pub fn set_player(&self, gamertag: &str) {
        self.known.register_player(&Game::Minecraft, gamertag);
        self.session.set_player(&Game::Minecraft, Some(gamertag));
    }

    pub fn clear_player(&self) {
        self.session.set_player(&Game::Minecraft, None);
    }

    // The JSON log, Sentry and the analytics batch carry the same session id, or the
    // surfaces cannot be correlated during triage.
    pub fn session_id(&self) -> String {
        self.session.session_id()
    }

    /// The events waiting for the next flush, as they will be sent.
    pub fn queued(&self) -> Vec<QueuedEvent> {
        self.queue.lock().clone()
    }

    pub fn set_user(&self, user_id: &str) {
        for provider in &self.providers {
            provider.set_user(user_id);
        }
    }

    pub fn breadcrumb(&self, category: &str, message: &str, level: AnalyticsLevel) {
        if !self.telemetry.is_enabled() {
            return;
        }
        for provider in &self.providers {
            provider.breadcrumb(category, message, level);
        }
    }

    pub fn capture_message(&self, message: &str, level: AnalyticsLevel, tags: &[(String, String)]) {
        if !self.telemetry.is_enabled() {
            return;
        }
        for provider in &self.providers {
            provider.capture_message(message, level, tags);
        }
    }

    pub fn track(&self, event: AnalyticsEvent, data: Option<AnalyticsEventData>) {
        if !self.telemetry.is_enabled() {
            return;
        }

        let refs = self.session.refs();
        let queued = QueuedEvent {
            event,
            properties: data.map(|data| self.sanitize(data)),
            timestamp: Utc::now(),
            server_ref: refs.server_ref,
            server_kind: refs.server_kind,
            player_ref: refs.player_ref,
            ref_key: self.session.key_id(),
        };

        self.queue.lock().push(queued);
    }

    pub async fn flush(&self) -> Result<(), anyhow::Error> {
        let events: Vec<QueuedEvent> = {
            let mut queue = self.queue.lock();
            queue.drain(..).collect()
        };

        if events.is_empty() {
            return Ok(());
        }

        let batch_providers: Vec<&AnalyticsProviderType> = self
            .providers
            .iter()
            .filter(|p| p.handles_batches())
            .collect();

        if batch_providers.is_empty() {
            return Ok(());
        }

        // Read at send time rather than held, so a batch queued before an identity
        // change is not attributed to the retired id.
        let platform_id = self.platform_id.get();
        let session_id = self.session.session_id();
        let results = join_all(
            batch_providers
                .iter()
                .map(|p| p.send_batch(&events, &platform_id, &session_id)),
        )
        .await;

        let any_success = results.iter().any(|r| r.is_ok());
        for err in results.iter().filter_map(|r| r.as_ref().err()) {
            curia::warn!("analytics provider flush failed", {
                error: err.to_string(),
            });
        }

        if !any_success {
            let requeue_count = events.len();
            let mut queue = self.queue.lock();
            queue.extend(events);
            curia::warn!("all analytics providers failed; events re-queued", {
                events: requeue_count,
            });
        }

        Ok(())
    }
}
