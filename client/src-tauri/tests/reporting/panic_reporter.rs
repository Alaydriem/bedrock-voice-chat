use std::panic::{self, AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bvc_client_lib::logging::Telemetry;
use bvc_client_lib::reporting::{
    ErrorKind, ErrorReport, MemoryHandler, PanicReporter, Report, ReportHandlerType, ReportHub,
};
use tauri_plugin_curia::curia::Level;

// The switch is off throughout: a panic is sent whatever it says.
fn hub(handlers: &[&MemoryHandler]) -> Arc<ReportHub> {
    Arc::new(ReportHub::new(
        Arc::new(Telemetry::new(false)),
        Level::Info,
        handlers
            .iter()
            .map(|h| ReportHandlerType::Memory((*h).clone()))
            .collect(),
    ))
}

// The hook is process wide, so only the reports of this test's own panic are taken.
fn panics(handler: &MemoryHandler, message: &str) -> Vec<ErrorReport> {
    handler
        .reports()
        .into_iter()
        .filter_map(|report| match report {
            Report::Error(error) if error.message == message => Some(error),
            _ => None,
        })
        .collect()
}

fn panic_on_thread(name: &str, message: &'static str) {
    let joined = std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || panic!("{message}"))
        .expect("thread")
        .join();
    assert!(joined.is_err());
}

#[test]
fn a_thread_panic_is_reported_with_its_location() {
    let memory = MemoryHandler::new();
    let hub = hub(&[&memory]);
    PanicReporter::install(hub.clone());

    panic_on_thread("audio-test", "thread panic for location");
    hub.shutdown();

    let reports = panics(&memory, "thread panic for location");
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report.kind, ErrorKind::Panic);
    assert!(!report.handled);
    assert_eq!(report.context["thread"], "audio-test");
    assert_eq!(report.context["file"], file!());
    let line = report.context["line"].as_u64().expect("line");
    let column = report.context["column"].as_u64().expect("column");
    assert!(line > 0 && column > 0);
    assert_eq!(
        report.location.as_deref(),
        Some(format!("{}:{line}:{column}", file!()).as_str())
    );
}

#[test]
fn the_previous_hook_still_runs() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    panic::set_hook(Box::new(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
    }));
    let hub = hub(&[&MemoryHandler::new()]);
    PanicReporter::install(hub.clone());

    panic_on_thread("previous-hook-test", "previous hook panic");

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    hub.shutdown();
}

#[test]
fn a_panic_in_a_report_worker_is_not_reported() {
    let broken = MemoryHandler::panicking();
    let healthy = MemoryHandler::new();
    let hub = hub(&[&broken, &healthy]);
    PanicReporter::install(hub.clone());

    hub.report(Report::Error(ErrorReport::new(
        ErrorKind::Web,
        "name".to_string(),
        "web error".to_string(),
    )));
    let started = Instant::now();
    while hub.panics() == 0 && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    hub.shutdown();

    assert_eq!(hub.panics(), 1);
    assert!(panics(&healthy, "memory handler told to fail").is_empty());
    assert_eq!(healthy.reports().len(), 1);
}

#[test]
fn a_panic_on_the_installing_thread_waits_and_leaves_the_hub_running() {
    let memory = MemoryHandler::new();
    let hub = hub(&[&memory]);
    PanicReporter::install(hub.clone());

    let caught = catch_unwind(AssertUnwindSafe(|| panic!("installing thread panic")));

    assert!(caught.is_err());
    // Delivered and flushed before the panic went on, with no shutdown
    assert_eq!(panics(&memory, "installing thread panic").len(), 1);
    assert!(memory.flushes() >= 1);

    panic_on_thread("after-test", "panic after the wait");
    hub.shutdown();
    assert_eq!(panics(&memory, "panic after the wait").len(), 1);
}

#[test]
fn a_panic_on_another_thread_does_not_wait() {
    let (release, gate) = flume::bounded(0);
    let blocked = MemoryHandler::blocking(gate);
    let hub = hub(&[&blocked]);
    PanicReporter::install(hub.clone());

    let started = Instant::now();
    panic_on_thread("no-wait-test", "other thread panic");

    assert!(started.elapsed() < Duration::from_secs(1));
    drop(release);
    hub.shutdown();
}
