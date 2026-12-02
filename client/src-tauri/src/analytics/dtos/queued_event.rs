use common::structs::{AnalyticsEvent, AnalyticsEventData};

#[derive(Debug, Clone)]
pub struct QueuedEvent {
    pub event: AnalyticsEvent,
    pub properties: Option<AnalyticsEventData>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub server_ref: Option<String>,
    pub server_kind: Option<&'static str>,
    pub player_ref: Option<String>,
    pub ref_key: &'static str,
}
