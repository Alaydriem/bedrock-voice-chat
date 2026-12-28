use serde_json::{Value, json};
use tauri_plugin_curia::curia::Level;

use crate::logging::Vocabulary;
use crate::reporting::LogReport;

/// One log line as an OTLP log record.
pub struct LogRecord {
    record: Value,
}

impl LogRecord {
    // `shared` holds what is true of the session and the device, and wins over a field of the
    // line that has the same name.
    pub fn new(report: &LogReport, distinct_id: String, shared: &[(String, String)]) -> Self {
        let routed = Vocabulary::route(&report.event.fields);

        let mut attributes = routed.attributes;
        for (key, value) in routed.tags {
            attributes.insert(key, value.into());
        }
        attributes.insert("logger.target".into(), report.event.target.clone().into());
        for (key, value) in shared {
            attributes.insert(key.clone(), value.clone().into());
        }
        attributes.insert("posthogDistinctId".into(), distinct_id.into());

        let (severity_number, severity_text) = Self::severity(report.event.level);
        let attributes: Vec<Value> = attributes
            .into_iter()
            .map(|(key, value)| json!({ "key": key, "value": Self::any_value(value) }))
            .collect();

        Self {
            record: json!({
                // OTLP JSON carries 64-bit numbers as strings.
                "timeUnixNano": report
                    .event
                    .timestamp
                    .timestamp_nanos_opt()
                    .unwrap_or_default()
                    .to_string(),
                "severityNumber": severity_number,
                "severityText": severity_text,
                "body": { "stringValue": report.body() },
                "attributes": attributes,
            }),
        }
    }

    pub fn into_value(self) -> Value {
        self.record
    }

    fn any_value(value: Value) -> Value {
        match value {
            Value::String(s) => json!({ "stringValue": s }),
            Value::Bool(b) => json!({ "boolValue": b }),
            Value::Number(n) => match n.as_i64() {
                Some(i) => json!({ "intValue": i.to_string() }),
                None => json!({ "doubleValue": n.as_f64().unwrap_or_default() }),
            },
            other => json!({ "stringValue": other.to_string() }),
        }
    }

    fn severity(level: Level) -> (u8, &'static str) {
        match level {
            Level::Error => (17, "ERROR"),
            Level::Warn => (13, "WARN"),
            Level::Info => (9, "INFO"),
            Level::Debug => (5, "DEBUG"),
            Level::Trace => (1, "TRACE"),
        }
    }
}
