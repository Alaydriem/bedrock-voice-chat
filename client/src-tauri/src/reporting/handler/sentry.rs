use std::collections::BTreeMap;
use std::time::Duration;

use tauri_plugin_curia::curia;

use crate::logging::Vocabulary;
use crate::reporting::{ErrorKind, ErrorReport, LogReport, Report};

use super::ReportHandler;

const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct SentryHandler;

impl SentryHandler {
    pub fn new() -> Self {
        Self
    }

    // Ordering matters: breadcrumbs are attached to whatever Issue is captured after them, so
    // logs and errors run on this one thread rather than racing between two.
    fn deliver_log(report: &LogReport) {
        let routed = Vocabulary::route(&report.event.fields);
        let body = report.body();

        let mut attributes: BTreeMap<String, sentry::protocol::LogAttribute> = Default::default();

        for (key, value) in &routed.attributes {
            attributes.insert(key.clone(), Self::attribute(value));
        }
        for (key, value) in &routed.tags {
            attributes.insert(key.clone(), value.clone().into());
        }

        attributes.insert("logger.target".into(), report.event.target.clone().into());

        if report.as_log {
            sentry::Hub::current().capture_log(sentry::protocol::Log {
                level: Self::log_level(report.event.level),
                body: body.clone(),
                trace_id: None,
                timestamp: std::time::SystemTime::now(),
                severity_number: None,
                attributes,
            });
        }

        let mut data: BTreeMap<String, serde_json::Value> = Default::default();
        for (key, value) in &routed.attributes {
            data.insert(key.clone(), value.clone());
        }
        for (key, value) in &routed.tags {
            data.insert(key.clone(), serde_json::Value::String(value.clone()));
        }

        sentry::add_breadcrumb(sentry::Breadcrumb {
            ty: "log".into(),
            level: Self::breadcrumb_level(report.event.level),
            category: Some(report.event.target.clone()),
            message: Some(body),
            data,
            ..Default::default()
        });
    }

    fn deliver_error(report: &ErrorReport) {
        let context: BTreeMap<String, serde_json::Value> = report
            .context
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        sentry::with_scope(
            |scope| {
                // The fingerprint is the fault's name rather than the message text.
                if let Some(fingerprint) = report.fingerprint.as_deref() {
                    scope.set_fingerprint(Some(&[fingerprint]));
                }
                for (key, value) in &report.tags {
                    scope.set_tag(key, value);
                }
                if !context.is_empty() {
                    scope.set_context("fields", sentry::protocol::Context::Other(context));
                }
            },
            || {
                sentry::capture_event(sentry::protocol::Event {
                    level: Self::breadcrumb_level(report.level),
                    logger: report.logger.clone(),
                    message: Some(report.message.clone()),
                    ..Default::default()
                });
            },
        );
    }

    fn attribute(value: &serde_json::Value) -> sentry::protocol::LogAttribute {
        match value {
            serde_json::Value::String(s) => s.clone().into(),
            serde_json::Value::Bool(b) => (*b).into(),
            serde_json::Value::Number(n) => match n.as_i64() {
                Some(i) => i.into(),
                None => n.as_f64().unwrap_or_default().into(),
            },
            other => other.to_string().into(),
        }
    }

    fn log_level(level: curia::Level) -> sentry::protocol::LogLevel {
        match level {
            curia::Level::Error => sentry::protocol::LogLevel::Error,
            curia::Level::Warn => sentry::protocol::LogLevel::Warn,
            curia::Level::Info => sentry::protocol::LogLevel::Info,
            curia::Level::Debug => sentry::protocol::LogLevel::Debug,
            curia::Level::Trace => sentry::protocol::LogLevel::Trace,
        }
    }

    fn breadcrumb_level(level: curia::Level) -> sentry::Level {
        match level {
            curia::Level::Error => sentry::Level::Error,
            curia::Level::Warn => sentry::Level::Warning,
            curia::Level::Info => sentry::Level::Info,
            curia::Level::Debug | curia::Level::Trace => sentry::Level::Debug,
        }
    }
}

impl ReportHandler for SentryHandler {
    fn name(&self) -> &'static str {
        "sentry"
    }

    // The Sentry SDKs capture panics and web errors themselves, so taking them here would
    // report each one twice.
    fn accepts(&self, report: &Report) -> bool {
        match report {
            Report::Log(_) => true,
            Report::Error(error) => {
                matches!(error.kind, ErrorKind::Defect | ErrorKind::Message)
            }
        }
    }

    fn handle(&self, report: &Report) {
        match report {
            Report::Log(log) => Self::deliver_log(log),
            Report::Error(error) => Self::deliver_error(error),
        }
    }

    fn flush(&self) {
        if let Some(client) = sentry::Hub::current().client() {
            client.flush(Some(FLUSH_TIMEOUT));
        }
    }
}
