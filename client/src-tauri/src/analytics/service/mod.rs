use crate::analytics::AnalyticsContext;
use crate::analytics::AnalyticsLevel;
use crate::analytics::AnalyticsProvider;
use crate::analytics::AnalyticsProviderType;
use crate::analytics::PlatformId;
use crate::analytics::dtos::QueuedEvent;
use crate::logging::Telemetry;
use chrono::Utc;
use common::structs::{AnalyticsEvent, AnalyticsEventData};
use futures_util::future::join_all;
use std::sync::Arc;
use tauri_plugin_curia::curia;
pub struct AnalyticsService {
    providers: Vec<AnalyticsProviderType>,
    queue: parking_lot::Mutex<Vec<QueuedEvent>>,
    context: Arc<AnalyticsContext>,
    telemetry: Arc<Telemetry>,
    platform_id: Arc<PlatformId>,
}

impl AnalyticsService {
    pub fn new(
        telemetry: Arc<Telemetry>,
        platform_id: Arc<PlatformId>,
        context: Arc<AnalyticsContext>,
    ) -> Self {
        Self {
            providers: Vec::new(),
            queue: parking_lot::Mutex::new(Vec::new()),
            context,
            telemetry,
            platform_id,
        }
    }

    pub fn add_provider(&mut self, provider: AnalyticsProviderType) {
        self.providers.push(provider);
    }

    pub fn set_connected_server(&self, server: Option<String>) {
        self.context.set_server(server);
    }

    /// The raw server address, kept for local use. Telemetry carries a reference instead.
    pub fn connected_server(&self) -> Option<String> {
        self.context.connected_server()
    }

    pub fn clear_connected_server(&self) {
        self.set_connected_server(None);
    }

    pub fn set_player(&self, game: &common::Game, gamertag: &str) {
        self.context.set_player(game, gamertag);
    }

    pub fn clear_player(&self) {
        self.context.clear_player();
    }

    // The JSON log and the analytics batch must carry the same session id, or
    // the two surfaces cannot be correlated during triage.
    pub fn session_id(&self) -> &str {
        self.context.session_id()
    }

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

        let queued = QueuedEvent {
            event,
            properties: data,
            timestamp: Utc::now(),
            server_ref: self.context.server_ref(),
            server_kind: self.context.server_kind(),
            player_ref: self.context.player_ref(),
            ref_key: self.context.key_id(),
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
        let results = join_all(
            batch_providers
                .iter()
                .map(|p| p.send_batch(&events, &platform_id, self.context.session_id())),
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
