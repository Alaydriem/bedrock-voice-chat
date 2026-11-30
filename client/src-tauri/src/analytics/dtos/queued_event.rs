use common::structs::{AnalyticsEvent, AnalyticsEventData};
use common::telemetry::ServerKind;

#[derive(Debug, Clone)]
pub struct QueuedEvent {
    pub event: AnalyticsEvent,
    pub properties: Option<AnalyticsEventData>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub server_ref: Option<String>,
    pub server_kind: Option<ServerKind>,
    pub player_ref: Option<String>,
    // `prod` or `dev`: which key the references were computed with.
    pub ref_key: &'static str,
}
