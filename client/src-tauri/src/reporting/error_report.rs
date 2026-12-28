use chrono::{DateTime, Utc};
use common::request::WebErrorReport;
use serde_json::{Map, Value};
use tauri_plugin_curia::curia::Level;

use super::ErrorKind;

#[derive(Clone)]
pub struct ErrorReport {
    pub kind: ErrorKind,
    pub name: String,
    pub message: String,
    pub level: Level,
    pub handled: bool,
    pub location: Option<String>,
    pub stack: Option<String>,
    // Groups reports of one fault together whatever their message says.
    pub fingerprint: Option<String>,
    pub tags: Vec<(String, String)>,
    pub timestamp: DateTime<Utc>,
    // The module that raised it.
    pub logger: Option<String>,
    // Detail that travels with the report but is never indexed.
    pub context: Map<String, Value>,
}

impl ErrorReport {
    // In characters. The webview chooses the text of its errors, so each part has a limit.
    pub const WEB_NAME_LIMIT: usize = 128;
    pub const WEB_MESSAGE_LIMIT: usize = 2048;
    pub const WEB_STACK_LIMIT: usize = 8192;

    // A handled error raised now. Callers set whatever else they know.
    pub fn new(kind: ErrorKind, name: String, message: String) -> Self {
        Self {
            kind,
            name,
            message,
            level: Level::Error,
            handled: true,
            location: None,
            stack: None,
            fingerprint: None,
            tags: Vec::new(),
            timestamp: Utc::now(),
            logger: None,
            context: Map::new(),
        }
    }

    // An error that nothing in the webview caught.
    pub fn web(report: WebErrorReport) -> Self {
        let mut error = Self::new(
            ErrorKind::Web,
            Self::cut(report.name, Self::WEB_NAME_LIMIT),
            Self::cut(report.message, Self::WEB_MESSAGE_LIMIT),
        );
        error.handled = false;
        error.stack = report
            .stack
            .map(|stack| Self::cut(stack, Self::WEB_STACK_LIMIT));
        error
    }

    fn cut(mut text: String, limit: usize) -> String {
        if let Some((end, _)) = text.char_indices().nth(limit) {
            text.truncate(end);
            // The report waits in a queue, so the rest of the text is given back now.
            text.shrink_to_fit();
        }
        text
    }
}
