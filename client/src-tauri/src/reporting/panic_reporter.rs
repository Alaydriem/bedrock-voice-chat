use std::panic::{self, PanicHookInfo};
use std::sync::Arc;
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::{ErrorKind, ErrorReport, Report, ReportHub, ReportWorker};

// How long a panic on the installing thread waits for the report to be sent.
const DELIVERY_DEADLINE: Duration = Duration::from_secs(2);

/// Hands every panic to the report hub, then to the hook that was there before.
///
/// Runs inside the panic hook, so it must not panic, log or take a lock of the app's.
pub struct PanicReporter {
    hub: Arc<ReportHub>,
    // The thread that installed the hook, which is the app's main thread. Its panic can end
    // the process, so it waits. No other thread does: it may be an audio thread.
    main_thread: ThreadId,
}

impl PanicReporter {
    fn new(hub: Arc<ReportHub>) -> Self {
        Self {
            hub,
            main_thread: thread::current().id(),
        }
    }

    pub fn install(hub: Arc<ReportHub>) {
        let reporter = Self::new(hub);
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| reporter.handle(info, &previous)));
    }

    fn handle(&self, info: &PanicHookInfo<'_>, previous: &dyn Fn(&PanicHookInfo<'_>)) {
        let current = thread::current();
        let name = current.name().unwrap_or("<unnamed>");

        // A report about a failing handler would go back to the same handler, and fail again.
        let in_worker = name.starts_with(ReportWorker::THREAD_PREFIX);
        if !in_worker {
            self.hub
                .report(Report::Error(Self::error_report(info, name)));
        }

        previous(info);

        if !in_worker && current.id() == self.main_thread {
            self.hub.flush_within(DELIVERY_DEADLINE);
        }
    }

    // No backtrace: capturing and naming the frames is slow, and takes a lock in the
    // standard library.
    fn error_report(info: &PanicHookInfo<'_>, thread_name: &str) -> ErrorReport {
        let mut report = ErrorReport::new(
            ErrorKind::Panic,
            "panic".to_string(),
            Self::message(info).to_string(),
        );
        report.handled = false;
        report
            .context
            .insert("thread".to_string(), thread_name.into());

        if let Some(location) = info.location() {
            let (file, line, column) = (location.file(), location.line(), location.column());
            report.location = Some(format!("{file}:{line}:{column}"));
            report.context.insert("file".to_string(), file.into());
            report.context.insert("line".to_string(), line.into());
            report.context.insert("column".to_string(), column.into());
        }

        report
    }

    fn message<'a>(info: &'a PanicHookInfo<'_>) -> &'a str {
        let payload = info.payload();
        payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("Box<dyn Any>")
    }
}
