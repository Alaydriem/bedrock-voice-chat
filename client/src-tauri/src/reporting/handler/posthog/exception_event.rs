use common::structs::analytics::posthog::CaptureEvent;
use serde_json::{Map, Value, json};

use crate::reporting::{ErrorKind, ErrorReport};

/// One error in the shape PostHog error tracking reads.
pub struct ExceptionEvent {
    event: CaptureEvent<Map<String, Value>>,
}

impl ExceptionEvent {
    // `shared` holds what is true of the session and the device, and wins over a field of the
    // report that has the same name.
    pub fn new(report: &ErrorReport, distinct_id: String, shared: &[(String, String)]) -> Self {
        let mut properties = Map::new();
        for (key, value) in &report.tags {
            properties.insert(key.clone(), value.clone().into());
        }

        let mut exception = json!({
            "type": report.name,
            "value": report.message,
            "mechanism": {
                "handled": report.handled,
                // Made by the app, not thrown by the code that failed.
                "synthetic": matches!(report.kind, ErrorKind::Defect | ErrorKind::Message),
            },
        });
        if let Some(location) = report.location.as_deref() {
            let lang = match report.kind {
                ErrorKind::Web => "javascript",
                _ => "rust",
            };
            exception["stacktrace"] = json!({
                "type": "raw",
                "frames": [{ "platform": "custom", "lang": lang, "function": location }],
            });
        }

        properties.insert("$exception_list".to_string(), json!([exception]));
        properties.insert("is_debug".to_string(), cfg!(debug_assertions).into());
        properties.insert(
            "$exception_level".to_string(),
            Self::level(report).to_string().into(),
        );
        if let Some(fingerprint) = report.fingerprint.as_deref() {
            properties.insert("$exception_fingerprint".to_string(), fingerprint.into());
        }
        if let Some(stack) = report.stack.as_deref() {
            properties.insert("stack".to_string(), stack.into());
        }
        if let Some(logger) = report.logger.as_deref() {
            properties.insert("logger".to_string(), logger.into());
        }
        if !report.context.is_empty() {
            properties.insert("context".to_string(), report.context.clone().into());
        }
        for (key, value) in shared {
            properties.insert(key.clone(), value.clone().into());
        }

        Self {
            event: CaptureEvent {
                event: "$exception".to_string(),
                distinct_id,
                timestamp: report.timestamp,
                properties,
            },
        }
    }

    pub fn into_capture(self) -> CaptureEvent<Map<String, Value>> {
        self.event
    }

    fn level(report: &ErrorReport) -> &'static str {
        match report.level {
            tauri_plugin_curia::curia::Level::Error => "error",
            tauri_plugin_curia::curia::Level::Warn => "warning",
            tauri_plugin_curia::curia::Level::Info => "info",
            _ => "debug",
        }
    }
}
