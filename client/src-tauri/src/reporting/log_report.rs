use tauri_plugin_curia::curia::LogEvent;

use crate::logging::LogThrottle;

#[derive(Clone)]
pub struct LogReport {
    pub event: LogEvent,
    pub suppressed: u32,
    // Every report is trail for the next error. Only a warning or worse is also a log record;
    // quiet traffic rides along as breadcrumbs.
    pub as_log: bool,
}

impl LogReport {
    pub fn new(event: LogEvent, suppressed: u32, as_log: bool) -> Self {
        Self {
            event,
            suppressed,
            as_log,
        }
    }

    // The message, with the count of identical lines the throttle held back.
    pub fn body(&self) -> String {
        if self.suppressed == 0 {
            return self.event.message.clone();
        }

        format!(
            "{} [+{} identical suppressed in last {}s]",
            self.event.message,
            self.suppressed,
            LogThrottle::WINDOW_SECS
        )
    }
}
