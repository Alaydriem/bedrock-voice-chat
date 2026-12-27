use crate::analytics::{AnalyticsContext, PlatformId};
use crate::reporting::Report;

/// A report waiting to be sent, with what was true when it was raised.
pub struct CapturedReport {
    pub report: Report,
    // Unset when setup had not yet read the stored ID.
    pub distinct_id: Option<String>,
    pub fields: Vec<(String, String)>,
}

impl CapturedReport {
    pub fn new(report: Report, platform_id: &PlatformId, context: &AnalyticsContext) -> Self {
        let id = platform_id.get();
        let fields = [
            ("player_ref", context.player_ref()),
            ("server_ref", context.server_ref()),
            ("server_kind", context.server_kind().map(str::to_string)),
        ]
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| (key.to_string(), value)))
        .collect();

        Self {
            report,
            distinct_id: (!id.is_empty()).then_some(id),
            fields,
        }
    }
}
