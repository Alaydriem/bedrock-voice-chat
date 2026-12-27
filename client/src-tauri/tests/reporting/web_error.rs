use std::sync::Arc;

use bvc_client_lib::logging::Telemetry;
use bvc_client_lib::reporting::{
    ErrorKind, ErrorReport, MemoryHandler, Report, ReportHandler, ReportHandlerType, ReportHub,
    SentryHandler,
};
use common::request::WebErrorReport;
use tauri_plugin_curia::curia::Level;

fn web_error(name: String, message: String, stack: Option<String>) -> Report {
    Report::Error(ErrorReport::web(WebErrorReport {
        name,
        message,
        stack,
    }))
}

#[test]
fn a_web_error_is_delivered_with_the_switch_off_and_not_to_sentry() {
    let handler = MemoryHandler::new();
    let hub = ReportHub::new(
        Arc::new(Telemetry::new(false)),
        Level::Info,
        vec![ReportHandlerType::Memory(handler.clone())],
    );
    let report = web_error(
        "TypeError".to_string(),
        "boom".to_string(),
        Some("at boot (app.js:1:2)".to_string()),
    );
    assert!(!SentryHandler::new().accepts(&report));

    hub.report(report);
    hub.shutdown();

    let reports = handler.reports();
    let [Report::Error(error)] = reports.as_slice() else {
        panic!("expected one error");
    };
    assert_eq!(error.kind, ErrorKind::Web);
    assert!(!error.handled);
    assert_eq!(error.name, "TypeError");
    assert_eq!(error.message, "boom");
    assert_eq!(error.stack.as_deref(), Some("at boot (app.js:1:2)"));
}

#[test]
fn a_long_web_error_is_cut_between_characters() {
    // Two bytes each, so a cut by bytes would fall inside one.
    let long = "é".repeat(20_000);
    let Report::Error(error) = web_error(long.clone(), long.clone(), Some(long)) else {
        unreachable!()
    };

    assert_eq!(error.name, "é".repeat(ErrorReport::WEB_NAME_LIMIT));
    assert_eq!(error.message, "é".repeat(ErrorReport::WEB_MESSAGE_LIMIT));
    assert_eq!(error.stack, Some("é".repeat(ErrorReport::WEB_STACK_LIMIT)));
}

#[test]
fn a_cut_web_error_does_not_keep_the_memory_of_the_whole_text() {
    let long = "a".repeat(1_000_000);
    let Report::Error(error) = web_error(long.clone(), long.clone(), Some(long)) else {
        unreachable!()
    };

    assert!(error.name.capacity() < 2 * ErrorReport::WEB_NAME_LIMIT);
    assert!(error.message.capacity() < 2 * ErrorReport::WEB_MESSAGE_LIMIT);
    assert!(error.stack.unwrap().capacity() < 2 * ErrorReport::WEB_STACK_LIMIT);
}
