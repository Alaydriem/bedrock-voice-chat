use std::sync::Arc;

use tauri::Wry;
use tauri_plugin_curia::curia::{Level, LogEvent, Sink};
use tauri_plugin_curia::{ConsoleSink, FileSink, WebviewSink};

use crate::reporting::ReportHub;

#[cfg(feature = "bedrock-protocol")]
use super::BedrockSink;

pub enum LogSinkType {
    Console(ConsoleSink),
    File(FileSink),
    #[allow(dead_code)]
    Webview(WebviewSink<Wry>),
    // Arc so the same hub can be managed for direct reports and the exit-time drain
    Report(Arc<ReportHub>),
    #[cfg(feature = "bedrock-protocol")]
    Bedrock(BedrockSink),
}

impl Sink for LogSinkType {
    fn level(&self) -> Level {
        match self {
            Self::Console(s) => s.level(),
            Self::File(s) => s.level(),
            Self::Webview(s) => s.level(),
            Self::Report(s) => s.level(),
            #[cfg(feature = "bedrock-protocol")]
            Self::Bedrock(s) => s.level(),
        }
    }

    fn emit(&self, event: &LogEvent) {
        match self {
            Self::Console(s) => s.emit(event),
            Self::File(s) => s.emit(event),
            Self::Webview(s) => s.emit(event),
            Self::Report(s) => s.emit(event),
            #[cfg(feature = "bedrock-protocol")]
            Self::Bedrock(s) => s.emit(event),
        }
    }
}
