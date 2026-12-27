use std::sync::Arc;
use std::time::{Duration, Instant};

use bvc_client_lib::logging::{Defect, Telemetry};
use bvc_client_lib::reporting::{
    ErrorKind, ErrorReport, MemoryHandler, Report, ReportHandler, ReportHandlerType, ReportHub,
    SentryHandler,
};
use tauri_plugin_curia::curia::{Fields, Level, LogEvent, Sink};

fn event(message: &str) -> LogEvent {
    LogEvent {
        level: Level::Error,
        target: "audio".to_string(),
        message: message.to_string(),
        fields: Fields::new(),
        timestamp: chrono::Utc::now(),
        file: None,
        line: None,
    }
}

fn defect_event(message: &str) -> LogEvent {
    let mut defect = event(message);
    defect
        .fields
        .insert("defect", Defect::AudioDeviceLost.as_str());
    defect.fields.insert("io", "input");
    defect.fields.insert("error", "synthetic");
    defect
}

fn error_report(kind: ErrorKind) -> Report {
    Report::Error(ErrorReport::new(
        kind,
        "name".to_string(),
        "message".to_string(),
    ))
}

fn hub(enabled: bool, handlers: &[&MemoryHandler]) -> ReportHub {
    ReportHub::new(
        Arc::new(Telemetry::new(enabled)),
        Level::Info,
        handlers
            .iter()
            .map(|h| ReportHandlerType::Memory((*h).clone()))
            .collect(),
    )
}

// A hub whose worker never takes from its queue, so the queue can be inspected.
fn paused(enabled: bool, level: Level, capacity: usize) -> ReportHub {
    ReportHub::with_capacity(
        Arc::new(Telemetry::new(enabled)),
        level,
        vec![ReportHandlerType::Memory(MemoryHandler::new())],
        capacity,
        true,
    )
}

fn kinds(handler: &MemoryHandler) -> Vec<String> {
    handler
        .reports()
        .iter()
        .map(|report| match report {
            Report::Log(_) => "Log".to_string(),
            Report::Error(error) => format!("{:?}", error.kind),
        })
        .collect()
}

#[test]
fn every_handler_gets_each_report() {
    let first = MemoryHandler::new();
    let second = MemoryHandler::new();
    let hub = hub(true, &[&first, &second]);

    hub.emit(&event("device failed"));
    hub.report(error_report(ErrorKind::Panic));
    hub.shutdown();

    assert_eq!(kinds(&first), ["Log", "Panic"]);
    assert_eq!(kinds(&second), ["Log", "Panic"]);
    assert!(first.flushes() >= 1, "shutdown must flush");
    assert!(second.flushes() >= 1, "shutdown must flush");
}

#[test]
fn a_panicking_handler_does_not_stop_the_other() {
    let broken = MemoryHandler::panicking();
    let healthy = MemoryHandler::new();
    let hub = hub(true, &[&broken, &healthy]);

    hub.report(error_report(ErrorKind::Panic));
    hub.report(error_report(ErrorKind::Web));
    hub.shutdown();

    assert_eq!(kinds(&healthy), ["Panic", "Web"]);
    // The broken handler's own worker survives its first failure
    assert_eq!(hub.panics(), 2);
}

#[test]
fn a_full_queue_drops_and_counts() {
    let hub = paused(true, Level::Info, 4);

    for _ in 0..10 {
        hub.report(error_report(ErrorKind::Web));
    }

    assert_eq!(hub.queued(), 4);
    assert_eq!(hub.dropped(), 6);
}

// Shuts the hub down on another thread, so that a shutdown which never returns fails the test
// instead of hanging it.
fn shutdown_within(hub: &Arc<ReportHub>, limit: Duration) -> bool {
    let (done_tx, done_rx) = flume::bounded(1);
    let hub = hub.clone();
    std::thread::spawn(move || {
        hub.shutdown();
        let _ = done_tx.send(());
    });
    done_rx.recv_timeout(limit).is_ok()
}

#[test]
fn shutdown_returns_when_a_handler_blocks() {
    let (release, gate) = flume::bounded(0);
    let blocked = MemoryHandler::blocking(gate);
    let hub = Arc::new(hub(true, &[&blocked]));
    hub.report(error_report(ErrorKind::Web));

    assert!(shutdown_within(&hub, Duration::from_secs(5)));

    drop(release);
}

#[test]
fn shutdown_drains_the_healthy_handler_when_another_blocks() {
    let (release, gate) = flume::bounded(0);
    let blocked = MemoryHandler::blocking(gate);
    let healthy = MemoryHandler::new();
    let hub = Arc::new(hub(true, &[&blocked, &healthy]));
    hub.report(error_report(ErrorKind::Panic));
    hub.report(error_report(ErrorKind::Web));

    assert!(shutdown_within(&hub, Duration::from_secs(5)));
    assert_eq!(kinds(&healthy), ["Panic", "Web"]);
    assert!(healthy.flushes() >= 1);
    assert!(
        shutdown_within(&hub, Duration::from_secs(1)),
        "a second call must return at once"
    );

    drop(release);
}

#[test]
fn a_blocked_handler_does_not_delay_the_other() {
    let (release, gate) = flume::bounded(0);
    let blocked = MemoryHandler::blocking(gate);
    let healthy = MemoryHandler::new();
    let hub = hub(true, &[&blocked, &healthy]);

    hub.report(error_report(ErrorKind::Web));

    let started = Instant::now();
    while healthy.reports().is_empty() && started.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(kinds(&healthy), ["Web"]);

    drop(release);
}

#[test]
fn a_queue_full_of_logs_still_takes_a_defect() {
    let handler = MemoryHandler::new();
    let hub = ReportHub::with_capacity(
        Arc::new(Telemetry::new(true)),
        Level::Info,
        vec![ReportHandlerType::Memory(handler.clone())],
        4,
        true,
    );

    for i in 0..10 {
        hub.emit(&event(&format!("distinct message {}", "x".repeat(i + 1))));
    }
    hub.emit(&defect_event("device lost"));
    hub.shutdown();

    assert_eq!(kinds(&handler), ["Log", "Log", "Log", "Defect"]);
    // Seven plain lines and the log half of the defect line
    assert_eq!(hub.dropped(), 8);
}

#[test]
fn switch_off_stops_logs_and_messages() {
    let handler = MemoryHandler::new();
    let hub = hub(false, &[&handler]);

    hub.emit(&event("device failed"));
    hub.report(error_report(ErrorKind::Message));
    hub.shutdown();

    assert!(handler.reports().is_empty());
}

#[test]
fn switch_off_still_delivers_panics_defects_and_web_errors() {
    let handler = MemoryHandler::new();
    let hub = hub(false, &[&handler]);

    hub.report(error_report(ErrorKind::Panic));
    hub.emit(&defect_event("device lost"));
    hub.report(error_report(ErrorKind::Web));
    hub.shutdown();

    assert_eq!(kinds(&handler), ["Panic", "Defect", "Web"]);
}

#[test]
fn a_defect_line_gives_one_log_and_one_error() {
    let handler = MemoryHandler::new();
    let hub = hub(true, &[&handler]);

    // The repeat is throttled, so it gives neither
    hub.emit(&defect_event("device lost"));
    hub.emit(&defect_event("device lost"));
    hub.shutdown();

    assert_eq!(kinds(&handler), ["Log", "Defect"]);

    let Some(Report::Error(error)) = handler.reports().pop() else {
        panic!("the second report must be the error");
    };
    assert_eq!(error.name, "AudioDeviceLost");
    assert_eq!(error.fingerprint.as_deref(), Some("AudioDeviceLost"));
    assert_eq!(error.message, "device lost");
    assert_eq!(error.logger.as_deref(), Some("audio"));
    assert!(
        error
            .tags
            .contains(&("io".to_string(), "input".to_string()))
    );
    assert_eq!(error.context["error"], "synthetic");
}

#[test]
fn the_sentry_handler_leaves_panics_and_web_errors_to_the_sdk() {
    let sentry = SentryHandler::new();

    assert!(sentry.accepts(&error_report(ErrorKind::Defect)));
    assert!(sentry.accepts(&error_report(ErrorKind::Message)));
    assert!(!sentry.accepts(&error_report(ErrorKind::Panic)));
    assert!(!sentry.accepts(&error_report(ErrorKind::Web)));
}

// The events the Sentry handler hands to the client, taken before anything is sent.
fn sentry_events(report: &Report) -> Vec<sentry::protocol::Event<'static>> {
    let events = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let seen = events.clone();
    let options = sentry::ClientOptions {
        dsn: "http://public@127.0.0.1:9/1".parse().ok(),
        transport: Some(Arc::new(sentry::transports::DefaultTransportFactory)),
        before_send: Some(Arc::new(move |event| {
            seen.lock().push(event);
            None
        })),
        ..Default::default()
    };
    let hub = sentry::Hub::new(
        Some(Arc::new(sentry::Client::from(options))),
        Arc::new(Default::default()),
    );
    sentry::Hub::run(Arc::new(hub), || SentryHandler::new().handle(report));
    events.lock().clone()
}

#[test]
fn a_captured_message_is_one_sentry_event_with_its_level_and_tags() {
    let mut error = ErrorReport::new(
        ErrorKind::Message,
        "message".to_string(),
        "protocol 9 rejected".to_string(),
    );
    error.level = Level::Warn;
    error.tags = vec![("minecraft.protocol".to_string(), "9".to_string())];

    let events = sentry_events(&Report::Error(error));

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].message.as_deref(), Some("protocol 9 rejected"));
    assert_eq!(events[0].level, sentry::Level::Warning);
    assert_eq!(events[0].tags["minecraft.protocol"], "9");
    assert!(events[0].contexts.get("fields").is_none());
}

#[test]
fn telemetry_disabled_short_circuits_before_the_throttle() {
    let hub = paused(false, Level::Info, 4);

    for i in 0..100 {
        hub.emit(&event(&format!("message {i}")));
    }

    assert_eq!(hub.dropped(), 0);
    assert_eq!(hub.queued(), 0);
}

#[test]
fn a_full_queue_drops_and_counts_rather_than_blocking() {
    let hub = paused(true, Level::Info, 4);

    // Distinct without digits: the throttle collapses digit runs, so numbered
    // messages would share one fingerprint and never reach the queue.
    for i in 0..64 {
        hub.emit(&event(&format!("distinct message {}", "x".repeat(i + 1))));
    }

    assert!(hub.dropped() > 0, "a full queue must drop");
    assert!(hub.queued() <= 4, "the queue must not grow past its bound");
}

#[test]
fn the_throttle_runs_before_the_queue() {
    let hub = paused(true, Level::Info, 4);

    // One fingerprint, repeated far past the queue bound. Were the throttle
    // after the queue this would overflow; before it, exactly one is admitted.
    for _ in 0..64 {
        hub.emit(&event("identical message"));
    }

    assert_eq!(hub.dropped(), 0);
    assert_eq!(hub.queued(), 1);
}

#[test]
fn quiet_traffic_is_queued_as_a_breadcrumb_rather_than_discarded() {
    let hub = paused(true, Level::Debug, 64);

    let mut info = event("player joined");
    info.level = Level::Info;
    hub.emit(&info);

    // Breadcrumbs are what give an Issue its trail, so quiet traffic still has
    // to reach the worker. It simply does not become a Sentry Log.
    assert_eq!(hub.queued(), 1);
    assert_eq!(hub.dropped(), 0);
}

#[test]
fn quiet_traffic_is_not_throttled() {
    let hub = paused(true, Level::Debug, 64);

    // The same info line repeated would be collapsed by the throttle if it were
    // on the log path. As breadcrumbs, every one is kept.
    for _ in 0..10 {
        let mut info = event("identical info");
        info.level = Level::Info;
        hub.emit(&info);
    }

    assert_eq!(hub.queued(), 10);
}

#[test]
fn a_repeated_warning_is_throttled_on_the_log_path() {
    let hub = paused(true, Level::Debug, 64);

    for _ in 0..10 {
        let mut warning = event("identical warning");
        warning.level = Level::Warn;
        hub.emit(&warning);
    }

    assert_eq!(hub.queued(), 1);
}
