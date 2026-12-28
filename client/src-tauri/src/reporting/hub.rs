use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri_plugin_curia::curia::{Level, LogEvent, Sink};

use crate::logging::{Defect, LogThrottle, Telemetry, ThrottleDecision, Vocabulary};

use super::{ErrorKind, ErrorReport, LogReport, Report, ReportHandlerType, ReportWorker};

// Sized for storm headroom after throttling, not for throughput. Logging is not an audio
// pipeline.
const QUEUE_CAPACITY: usize = 1024;

// For all handlers together. The app is closing, and a hung service must not hold it open.
const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(3);

// Third-party protocol crates. They are verbose by design and their traffic is diagnostic for
// the Connect pane, not for us. Left in, they both flood the log stream and push useful entries
// out of the breadcrumb buffer.
const EXCLUDED_TARGETS: &[&str] = &[
    "bedrock_protocol",
    "bedrock_client",
    "bedrock_network",
    "bedrock_server",
    "rust_raknet",
    "raknet",
    "rakrs",
];

pub struct ReportHub {
    telemetry: Arc<Telemetry>,
    throttle: LogThrottle,
    level: Level,
    workers: Vec<ReportWorker>,
}

impl ReportHub {
    pub fn new(telemetry: Arc<Telemetry>, level: Level, handlers: Vec<ReportHandlerType>) -> Self {
        Self::with_capacity(telemetry, level, handlers, QUEUE_CAPACITY, false)
    }

    pub fn with_capacity(
        telemetry: Arc<Telemetry>,
        level: Level,
        handlers: Vec<ReportHandlerType>,
        capacity: usize,
        start_paused: bool,
    ) -> Self {
        Self {
            telemetry,
            throttle: LogThrottle::new(),
            level,
            workers: handlers
                .into_iter()
                .map(|handler| ReportWorker::new(handler, capacity, start_paused))
                .collect(),
        }
    }

    pub fn is_excluded(target: &str) -> bool {
        EXCLUDED_TARGETS.iter().any(|t| target.starts_with(t))
    }

    // Never blocks: the caller may be an audio thread.
    pub fn report(&self, report: Report) {
        if self.is_switched_off(&report) {
            return;
        }

        let report = Arc::new(report);
        for worker in &self.workers {
            worker.offer(&report);
        }
    }

    // Reports lost to a full queue. Counted here; the app does not show the count.
    pub fn dropped(&self) -> u64 {
        self.workers.iter().map(ReportWorker::dropped).sum()
    }

    // Reports waiting in the fullest queue.
    pub fn queued(&self) -> usize {
        self.workers
            .iter()
            .map(ReportWorker::queued)
            .max()
            .unwrap_or(0)
    }

    // Handler calls that panicked. The workers survive them.
    pub fn panics(&self) -> u64 {
        self.workers.iter().map(ReportWorker::panics).sum()
    }

    // Waits for the handlers to send what is queued, and leaves them running.
    pub fn flush_within(&self, limit: Duration) {
        let flushed: Vec<_> = self
            .workers
            .iter()
            .map(ReportWorker::request_flush)
            .collect();
        Self::await_signals(&flushed, limit);
    }

    // Waits for the handlers to drain, so that the process does not exit under the last
    // reports. A handler that is not done in time is left behind.
    pub fn shutdown(&self) {
        // All are told to stop before any is waited on, so they drain side by side.
        self.workers.iter().for_each(ReportWorker::stop);

        let done: Vec<_> = self
            .workers
            .iter()
            .filter_map(ReportWorker::take_done)
            .collect();
        Self::await_signals(&done, SHUTDOWN_DEADLINE);
    }

    // Waits for every signal under one shared deadline. A dropped sender counts as signalled.
    fn await_signals(signals: &[flume::Receiver<()>], limit: Duration) {
        let deadline = Instant::now() + limit;
        for signal in signals {
            let _ = signal.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        }
    }

    // The telemetry switch covers usage: log lines and captured messages. Faults are always
    // reported.
    fn is_switched_off(&self, report: &Report) -> bool {
        let is_usage = match report {
            Report::Log(_) => true,
            Report::Error(error) => error.kind == ErrorKind::Message,
        };

        is_usage && !self.telemetry.is_enabled()
    }

    // Error sorts lowest, so "warn or worse" is <= Warn
    fn is_log_worthy(level: Level) -> bool {
        level <= Level::Warn
    }

    // A declared defect is grouped by its variant rather than by the message text.
    fn defect_report(defect: Defect, log: &LogReport) -> ErrorReport {
        let event = &log.event;
        let routed = Vocabulary::route(&event.fields);

        let mut report =
            ErrorReport::new(ErrorKind::Defect, defect.as_str().to_string(), log.body());
        report.level = event.level;
        report.location = event.file.as_ref().map(|file| match event.line {
            Some(line) => format!("{file}:{line}"),
            None => file.to_string(),
        });
        report.fingerprint = Some(defect.as_str().to_string());
        report.tags = routed.tags;
        report.timestamp = event.timestamp;
        report.logger = Some(event.target.clone());
        report.context = routed.context;
        report.context.extend(routed.attributes);
        report
    }
}

impl Sink for ReportHub {
    fn level(&self) -> Level {
        self.level
    }

    fn emit(&self, event: &LogEvent) {
        if self.workers.is_empty() {
            return;
        }

        // Only a declared defect becomes an error. Checked first so that a line which will
        // not be sent costs nothing further, throttle included.
        let defect = Defect::from_fields(&event.fields);
        if defect.is_none() && !self.telemetry.is_enabled() {
            return;
        }

        if Self::is_excluded(&event.target) {
            return;
        }

        // A warning or worse also becomes a log record, throttled so a repeating failure
        // cannot flood it. Quiet traffic is only trail, and is not throttled.
        let as_log = Self::is_log_worthy(event.level);
        let suppressed = if as_log {
            match self.throttle.evaluate(event) {
                ThrottleDecision::Suppress => return,
                ThrottleDecision::Emit { suppressed } => suppressed,
            }
        } else {
            0
        };

        let log = LogReport::new(event.clone(), suppressed, as_log);
        let error = defect.map(|defect| Self::defect_report(defect, &log));

        // The log goes first, so that it is part of the trail of the error.
        self.report(Report::Log(log));
        if let Some(error) = error {
            self.report(Report::Error(error));
        }
    }
}
