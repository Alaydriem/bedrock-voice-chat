use crate::analytics::AnalyticsContext;
use crate::analytics::AnalyticsLevel;
use crate::analytics::AnalyticsProvider;
use crate::analytics::AnalyticsProviderType;
use crate::analytics::PlatformId;
use crate::analytics::dtos::QueuedEvent;
use crate::logging::Telemetry;
use crate::reporting::{ErrorKind, ErrorReport, Report, ReportHub};
use chrono::Utc;
use common::structs::{AnalyticsEvent, AnalyticsEventData};
use futures_util::future::join_all;
use std::panic::Location;
use std::sync::Arc;
use tauri_plugin_curia::curia;
// How many events are held while the usage choice is not made.
const WAITING_LIMIT: usize = 200;

pub struct AnalyticsService {
    providers: Vec<AnalyticsProviderType>,
    queue: parking_lot::Mutex<Vec<QueuedEvent>>,
    context: Arc<AnalyticsContext>,
    telemetry: Arc<Telemetry>,
    platform_id: Arc<PlatformId>,
    report_hub: Option<Arc<ReportHub>>,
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
            report_hub: None,
        }
    }

    pub fn add_provider(&mut self, provider: AnalyticsProviderType) {
        self.providers.push(provider);
    }

    // Where captured messages go. Without one they go nowhere.
    pub fn set_report_hub(&mut self, report_hub: Arc<ReportHub>) {
        self.report_hub = Some(report_hub);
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

    // "No" drops every event that is not sent. "Yes" leaves them for the next flush. The queue
    // is locked across the change so that no event is added under the old answer.
    pub fn set_choice(&self, share: bool) {
        let mut queue = self.queue.lock();
        self.telemetry.set(share);
        if !share {
            queue.clear();
        }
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

    // The hub drops it while the telemetry switch is off.
    #[track_caller]
    pub fn capture_message(&self, message: &str, level: AnalyticsLevel, tags: &[(String, String)]) {
        let Some(report_hub) = &self.report_hub else {
            return;
        };

        let caller = Location::caller();
        let mut report = ErrorReport::new(
            ErrorKind::Message,
            "message".to_string(),
            message.to_string(),
        );
        report.level = level.into();
        report.tags = tags.to_vec();
        report.location = Some(format!("{}:{}", caller.file(), caller.line()));
        report_hub.report(Report::Error(report));
    }

    // While the usage choice is not made, events wait here and the oldest goes first.
    pub fn track(&self, event: AnalyticsEvent, data: Option<AnalyticsEventData>) {
        let queued = QueuedEvent {
            event,
            properties: data,
            timestamp: Utc::now(),
            server_ref: self.context.server_ref(),
            server_kind: self.context.server_kind(),
            player_ref: self.context.player_ref(),
        };

        let mut queue = self.queue.lock();
        if !self.telemetry.is_chosen() {
            if queue.len() >= WAITING_LIMIT {
                queue.remove(0);
            }
        } else if !self.telemetry.is_enabled() {
            return;
        }
        queue.push(queued);
    }

    pub async fn flush(&self) -> Result<(), anyhow::Error> {
        let events: Vec<QueuedEvent> = {
            let mut queue = self.queue.lock();
            if !self.telemetry.is_enabled() {
                return Ok(());
            }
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
        let results = join_all(batch_providers.iter().map(|p| {
            p.send_batch(
                &events,
                &platform_id,
                self.context.session_id(),
                &self.telemetry,
            )
        }))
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
            if !self.telemetry.is_enabled() {
                return Ok(());
            }
            queue.extend(events);
            curia::warn!("all analytics providers failed; events re-queued", {
                events: requeue_count,
            });
        }

        Ok(())
    }
}
