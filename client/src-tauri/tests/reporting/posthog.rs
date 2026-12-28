use std::sync::Arc;

use bvc_client_lib::analytics::{AnalyticsContext, PlatformId};
use bvc_client_lib::logging::{Defect, Telemetry};
use bvc_client_lib::reporting::{
    ErrorKind, ErrorReport, LogReport, MemoryHandler, PostHogHandler, Report, ReportHandler,
    ReportHandlerType, ReportHub,
};
use common::telemetry::Pseudonym;
use serde_json::Value;
use tauri_plugin_curia::curia::{self, Fields, Level, LogEvent};

use super::posthog_server::PostHogServer;

const KEY: &str = "phc_fake_test_key";

fn handler(
    server: &PostHogServer,
    telemetry: &Arc<Telemetry>,
    context: &Arc<AnalyticsContext>,
) -> PostHogHandler {
    PostHogHandler::new(
        server.host.clone(),
        KEY.to_string(),
        telemetry.clone(),
        PlatformId::new_shared("install-1".to_string()),
        context.clone(),
        None,
    )
}

fn context() -> Arc<AnalyticsContext> {
    AnalyticsContext::new_shared(Pseudonym::baked_shared())
}

fn event(level: Level, message: &str) -> LogEvent {
    let mut fields = Fields::new();
    fields.insert("error", "synthetic");
    LogEvent {
        level,
        target: "audio".to_string(),
        message: message.to_string(),
        fields,
        timestamp: chrono::Utc::now(),
        file: None,
        line: None,
    }
}

fn log(message: &str) -> Report {
    Report::Log(LogReport::new(event(Level::Warn, message), 0, true))
}

fn defect(name: &str) -> Report {
    let mut error = ErrorReport::new(ErrorKind::Defect, name.to_string(), "it broke".to_string());
    error.fingerprint = Some(name.to_string());
    Report::Error(error)
}

fn attribute<'a>(record: &'a Value, key: &str) -> Option<&'a str> {
    record["attributes"]
        .as_array()?
        .iter()
        .find(|a| a["key"] == key)?["value"]["stringValue"]
        .as_str()
}

#[test]
fn an_error_becomes_an_exception_event() {
    let server = PostHogServer::new();
    let context = context();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context);
    let name = Defect::AudioDeviceLost.as_str();

    let Report::Error(mut error) = defect(name) else {
        unreachable!()
    };
    error.location = Some("src/audio.rs:12".to_string());
    error.logger = Some("audio".to_string());
    error.context.insert("frames".to_string(), 3.into());
    handler.handle(&Report::Error(error));
    handler.handle(&defect(name));
    handler.flush();

    let events = server.events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event"], "$exception");
    assert_eq!(events[0]["distinct_id"], "install-1");

    let properties = &events[0]["properties"];
    let exception = &properties["$exception_list"][0];
    assert_eq!(exception["type"], name);
    assert_eq!(exception["value"], "it broke");
    assert_eq!(exception["mechanism"]["handled"], true);
    assert_eq!(exception["stacktrace"]["type"], "raw");
    let frame = &exception["stacktrace"]["frames"][0];
    assert_eq!(frame["platform"], "custom");
    assert_eq!(frame["lang"], "rust");
    assert_eq!(frame["function"], "src/audio.rs:12");
    assert_eq!(properties["$exception_fingerprint"], name);
    assert_eq!(properties["$session_id"], context.session_id());
    assert_eq!(properties["session_id"], context.session_id());
    assert_eq!(properties["logger"], "audio");
    assert_eq!(properties["is_debug"], cfg!(debug_assertions));
    assert_eq!(events[1]["properties"]["is_debug"], cfg!(debug_assertions));
    assert_eq!(properties["context"]["frames"], 3);

    let without_location = &events[1]["properties"]["$exception_list"][0];
    assert!(without_location.get("stacktrace").is_none());
}

#[test]
fn quiet_lines_are_not_sent() {
    let server = PostHogServer::new();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context());
    let quiet = Report::Log(LogReport::new(event(Level::Info, "quiet"), 0, false));

    assert!(!handler.accepts(&quiet));
    assert!(handler.accepts(&log("loud")));
    handler.handle(&quiet);
    handler.flush();

    assert!(server.paths().is_empty());
}

#[test]
#[allow(non_snake_case)]
fn log_carries_posthogDistinctId_and_session_id() {
    let server = PostHogServer::new();
    let context = context();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context);

    handler.handle(&log("device failed"));
    handler.flush();

    let head = server.head("/i/v1/logs");
    assert!(head.contains(&format!("authorization: bearer {KEY}")));
    let logs = server.logs();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["body"]["stringValue"], "device failed");
    assert_eq!(logs[0]["severityText"], "WARN");
    assert_eq!(attribute(&logs[0], "posthogDistinctId"), Some("install-1"));
    assert_eq!(
        attribute(&logs[0], "session_id"),
        Some(context.session_id())
    );
    assert_eq!(attribute(&logs[0], "sessionId"), Some(context.session_id()));
    assert_eq!(attribute(&logs[0], "error"), Some("synthetic"));
    let environment = if cfg!(debug_assertions) {
        "development"
    } else {
        "production"
    };
    assert_eq!(
        attribute(&server.resource(), "deployment.environment"),
        Some(environment)
    );
}

#[test]
fn twenty_reports_are_sent_without_a_flush() {
    let server = PostHogServer::new();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context());

    for i in 0..19 {
        handler.handle(&log(&format!("line {i}")));
    }
    assert!(server.paths().is_empty());
    handler.handle(&log("line 19"));

    assert_eq!(server.logs().len(), 20);
}

#[test]
fn a_failed_send_is_kept_and_retried() {
    let server = PostHogServer::new();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context());
    server.answer_with(500);

    handler.handle(&log("kept"));
    handler.handle(&defect("kept_defect"));
    handler.flush();
    assert_eq!(handler.failures(), 2);

    server.clear();
    server.answer_with(200);
    handler.flush();
    assert_eq!(server.paths(), ["/batch/", "/i/v1/logs"]);
    assert_eq!(server.events().len(), 1);
    assert_eq!(server.logs().len(), 1);

    server.clear();
    handler.flush();
    assert!(
        server.paths().is_empty(),
        "a sent report must not be sent twice"
    );
}

// The process-wide logger is installed here, which is sound because nextest runs each test in
// its own process.
#[test]
fn a_failure_creates_no_report() {
    let memory = MemoryHandler::new();
    let telemetry = Arc::new(Telemetry::new(true));
    let hub = ReportHub::new(
        telemetry.clone(),
        Level::Info,
        vec![ReportHandlerType::Memory(memory.clone())],
    );
    curia::Logger::install(Box::new(curia::Dispatcher::new(vec![hub])))
        .expect("no other logger in this process");
    let server = PostHogServer::new();
    server.answer_with(500);
    let handler = handler(&server, &telemetry, &context());

    curia::warn!("probe");
    handler.handle(&log("unsendable"));
    handler.handle(&defect("unsendable"));
    handler.flush();
    // Long enough for the hub's thread to deliver anything the handler had logged.
    std::thread::sleep(std::time::Duration::from_millis(500));

    assert!(handler.failures() > 0);
    assert_eq!(memory.reports().len(), 1, "only the probe");
}

#[test]
fn switch_off_drops_buffered_logs_but_keeps_errors() {
    let server = PostHogServer::new();
    let telemetry = Arc::new(Telemetry::new(true));
    let handler = handler(&server, &telemetry, &context());

    handler.handle(&log("buffered"));
    handler.handle(&Report::Error(ErrorReport::new(
        ErrorKind::Message,
        "captured".to_string(),
        "captured".to_string(),
    )));
    handler.handle(&defect("a_defect"));
    telemetry.set(false);
    for kind in [ErrorKind::Panic, ErrorKind::Web] {
        handler.handle(&Report::Error(ErrorReport::new(
            kind,
            format!("{kind:?}"),
            "after".to_string(),
        )));
    }
    handler.flush();

    let names: Vec<String> = server
        .events()
        .iter()
        .map(|e| {
            e["properties"]["$exception_list"][0]["type"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(names, ["a_defect", "Panic", "Web"]);
    assert!(server.logs().is_empty());

    telemetry.set(true);
    handler.flush();
    assert!(server.logs().is_empty(), "a dropped log must not come back");
}

#[test]
fn a_full_buffer_drops_logs_before_errors() {
    let server = PostHogServer::new();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context());
    server.answer_with(500);

    for i in 0..150 {
        handler.handle(&log(&format!("log {i}")));
    }
    for i in 0..100 {
        handler.handle(&defect(&format!("defect_{i}")));
    }
    server.clear();
    server.answer_with(200);
    handler.flush();

    let logs = server.logs();
    assert_eq!(server.events().len(), 100);
    assert_eq!(logs.len(), 100);
    assert_eq!(logs[0]["body"]["stringValue"], "log 50");
}

#[test]
fn switch_off_during_a_send_stops_the_logs() {
    let server = PostHogServer::new();
    let telemetry = Arc::new(Telemetry::new(true));
    let handler = handler(&server, &telemetry, &context());

    handler.handle(&defect("a_defect"));
    handler.handle(&log("buffered"));
    server.switch_off_on_next_request(telemetry.clone());
    handler.flush();

    assert_eq!(server.paths(), ["/batch/"]);
    telemetry.set(true);
    handler.flush();
    assert!(server.logs().is_empty(), "a dropped log must not come back");
}

#[test]
fn a_refused_error_does_not_block_the_next() {
    let server = PostHogServer::new();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context());
    server.refuse("poison", 400);

    handler.handle(&defect("poison"));
    handler.handle(&defect("good"));
    handler.flush();

    // The batch of two, then each on its own.
    assert_eq!(server.paths(), ["/batch/", "/batch/", "/batch/"]);
    assert_eq!(handler.failures(), 1);

    server.clear();
    handler.handle(&defect("next"));
    handler.flush();

    let events = server.events();
    assert_eq!(events.len(), 1, "the refused report must be gone");
    assert_eq!(
        events[0]["properties"]["$exception_list"][0]["type"],
        "next"
    );
}

#[test]
fn a_wrong_key_does_not_cause_one_request_for_each_report() {
    let server = PostHogServer::new();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context());
    server.answer_with(401);

    for i in 0..3 {
        handler.handle(&defect(&format!("defect_{i}")));
    }
    handler.handle(&log("one"));
    handler.handle(&log("two"));
    handler.flush();

    assert_eq!(server.paths(), ["/batch/", "/i/v1/logs"]);
    assert_eq!(handler.failures(), 5);

    server.clear();
    server.answer_with(200);
    handler.flush();
    assert!(
        server.paths().is_empty(),
        "a refused report must be dropped"
    );
}

#[test]
fn a_report_keeps_the_server_it_happened_on() {
    let server = PostHogServer::new();
    let context = context();
    let platform_id = PlatformId::new_shared(String::new());
    let handler = PostHogHandler::new(
        server.host.clone(),
        KEY.to_string(),
        Arc::new(Telemetry::new(true)),
        platform_id.clone(),
        context.clone(),
        None,
    );

    // Raised before the stored ID was read.
    handler.handle(&defect("early"));
    platform_id.set("install-1".to_string());
    context.set_server(Some("first.example.invalid".to_string()));
    let first = context.server_ref().unwrap();
    handler.handle(&defect("on_first"));
    handler.handle(&log("on first"));

    platform_id.set("install-2".to_string());
    context.set_server(Some("second.example.invalid".to_string()));
    handler.flush();

    let events = server.events();
    assert_eq!(events[0]["distinct_id"], "install-2");
    assert!(events[0]["properties"].get("server_ref").is_none());
    assert_eq!(events[1]["distinct_id"], "install-1");
    assert_eq!(events[1]["properties"]["server_ref"], first.as_str());
    let logs = server.logs();
    assert_eq!(attribute(&logs[0], "server_ref"), Some(first.as_str()));
    assert_eq!(attribute(&logs[0], "posthogDistinctId"), Some("install-1"));
}

#[test]
fn a_network_failure_stops_the_one_by_one_pass() {
    let server = PostHogServer::new();
    let handler = handler(&server, &Arc::new(Telemetry::new(true)), &context());
    // The batch holds the refused text, and every report on its own fails to arrive.
    server.refuse("poison", 400);
    server.answer_with(503);

    handler.handle(&defect("first"));
    handler.handle(&defect("poison"));
    handler.handle(&defect("last"));
    handler.flush();

    // The batch, then one report on its own.
    assert_eq!(server.paths(), ["/batch/", "/batch/"]);
    assert_eq!(handler.failures(), 1);

    server.clear();
    server.answer_with(200);
    handler.flush();

    let kept: Vec<_> = server.events()[..3]
        .iter()
        .map(|e| e["properties"]["$exception_list"][0]["type"].clone())
        .collect();
    assert_eq!(kept, ["first", "poison", "last"]);
}
