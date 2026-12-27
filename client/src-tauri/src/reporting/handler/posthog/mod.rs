mod captured_report;
mod exception_event;
mod log_record;
mod send_outcome;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use common::consts::variant::Variant;
use common::structs::analytics::posthog::BatchRequest;
use common::structs::app::DeviceInfo;
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::analytics::{AnalyticsContext, PlatformId};
use crate::logging::Telemetry;
use crate::reporting::{ErrorKind, Report};

use self::captured_report::CapturedReport;
use self::exception_event::ExceptionEvent;
use self::log_record::LogRecord;
use self::send_outcome::SendOutcome;
use super::ReportHandler;

const BATCH_SIZE: usize = 20;
const BUFFER_LIMIT: usize = 200;
const SEND_TIMEOUT: Duration = Duration::from_secs(5);

/// Sends errors to PostHog error tracking and warnings or worse to PostHog logs.
///
/// Never logs: a line about a failed send would come back here as one more report to send.
pub struct PostHogHandler {
    host: String,
    key: String,
    telemetry: Arc<Telemetry>,
    platform_id: Arc<PlatformId>,
    context: Arc<AnalyticsContext>,
    device: Option<DeviceInfo>,
    client: reqwest::Client,
    pending: Mutex<VecDeque<CapturedReport>>,
    // Reports taken since the last attempt to send.
    fresh: AtomicUsize,
    failures: AtomicU64,
}

impl PostHogHandler {
    pub fn new(
        host: String,
        key: String,
        telemetry: Arc<Telemetry>,
        platform_id: Arc<PlatformId>,
        context: Arc<AnalyticsContext>,
        device: Option<DeviceInfo>,
    ) -> Self {
        Self {
            host: host.trim_end_matches('/').to_string(),
            key,
            telemetry,
            platform_id,
            context,
            device,
            client: reqwest::Client::builder()
                .timeout(SEND_TIMEOUT)
                .build()
                .unwrap_or_default(),
            pending: Mutex::new(VecDeque::new()),
            fresh: AtomicUsize::new(0),
            failures: AtomicU64::new(0),
        }
    }

    // Requests to try again, and reports that were refused.
    pub fn failures(&self) -> u64 {
        self.failures.load(Ordering::Relaxed)
    }

    // The telemetry switch covers usage: log lines and captured messages.
    fn is_usage(report: &Report) -> bool {
        match report {
            Report::Log(_) => true,
            Report::Error(error) => error.kind == ErrorKind::Message,
        }
    }

    // Drops the oldest log first, and an error only when no log is left.
    fn trim(pending: &mut VecDeque<CapturedReport>) {
        while pending.len() > BUFFER_LIMIT {
            let oldest_log = pending
                .iter()
                .position(|c| matches!(c.report, Report::Log(_)));
            pending.remove(oldest_log.unwrap_or(0));
        }
    }

    // What cannot change while the app runs, under the names Sentry uses.
    fn shared_fields(&self) -> Vec<(String, String)> {
        let session = self.context.session_id().to_string();
        let mut fields = vec![("session_id".to_string(), session)];

        if let Some(device) = self.device.as_ref() {
            fields.push(("os.name".to_string(), device.os_name.clone()));
            let optional = [
                ("os.version", &device.os_version),
                ("os.build", &device.os_build),
                ("os.kernel_version", &device.kernel_version),
                ("device.manufacturer", &device.manufacturer),
                ("device.brand", &device.brand),
                ("device.model", &device.model),
                ("device.model_id", &device.model_id),
                ("device.family", &device.family),
            ];
            fields.extend(optional.into_iter().filter_map(|(key, value)| {
                value.as_ref().map(|value| (key.to_string(), value.clone()))
            }));
        }

        fields
    }

    // PostHog refuses an empty one, which is what there is before setup has read the stored ID.
    fn distinct_id(&self) -> String {
        let id = self.platform_id.get();
        if id.is_empty() {
            return self.context.session_id().to_string();
        }
        id
    }

    fn send_errors(&self, reports: &[&CapturedReport]) -> SendOutcome {
        let mut shared = self.shared_fields();
        shared.extend([
            (
                "$session_id".to_string(),
                self.context.session_id().to_string(),
            ),
            ("$os".to_string(), std::env::consts::OS.to_string()),
            (
                "$app_version".to_string(),
                env!("CARGO_PKG_VERSION").to_string(),
            ),
            (
                "$app_build".to_string(),
                option_env!("APP_BUILD_NUMBER")
                    .unwrap_or("local")
                    .to_string(),
            ),
        ]);

        let batch: Vec<_> = reports
            .iter()
            .filter_map(|captured| match &captured.report {
                Report::Error(error) => {
                    let mut fields = shared.clone();
                    fields.extend(captured.fields.iter().cloned());
                    let distinct_id = self.distinct_id_of(captured);
                    Some(ExceptionEvent::new(error, distinct_id, &fields).into_capture())
                }
                Report::Log(_) => None,
            })
            .collect();

        let body = BatchRequest {
            api_key: self.key.clone(),
            batch,
        };
        self.post(
            self.client
                .post(format!("{}/batch/", self.host))
                .json(&body),
        )
    }

    fn send_logs(&self, reports: &[&CapturedReport]) -> SendOutcome {
        let mut shared = self.shared_fields();
        // The name PostHog links a log to its session by.
        shared.push((
            "sessionId".to_string(),
            self.context.session_id().to_string(),
        ));

        let records: Vec<Value> = reports
            .iter()
            .filter_map(|captured| match &captured.report {
                Report::Log(log) => {
                    let mut fields = shared.clone();
                    fields.extend(captured.fields.iter().cloned());
                    let distinct_id = self.distinct_id_of(captured);
                    Some(LogRecord::new(log, distinct_id, &fields).into_value())
                }
                Report::Error(_) => None,
            })
            .collect();

        let body = json!({
            "resourceLogs": [{
                "resource": { "attributes": [
                    { "key": "service.name", "value": { "stringValue": "bvc-client" } },
                    { "key": "service.version", "value": { "stringValue": env!("CARGO_PKG_VERSION") } },
                    { "key": "os.type", "value": { "stringValue": std::env::consts::OS } },
                    { "key": "deployment.environment", "value": { "stringValue": Variant::get().to_string() } },
                ]},
                "scopeLogs": [{ "scope": { "name": "bvc" }, "logRecords": records }],
            }],
        });
        self.post(
            self.client
                .post(format!("{}/i/v1/logs", self.host))
                .bearer_auth(&self.key)
                .json(&body),
        )
    }

    fn distinct_id_of(&self, captured: &CapturedReport) -> String {
        captured
            .distinct_id
            .clone()
            .unwrap_or_else(|| self.distinct_id())
    }

    fn post(&self, request: reqwest::RequestBuilder) -> SendOutcome {
        // Sent from inside the runtime, where the timeout can be armed.
        let response = tauri::async_runtime::block_on(async move { request.send().await });
        let Ok(response) = response else {
            return SendOutcome::Retry;
        };

        match response.status().as_u16() {
            200..=299 => SendOutcome::Accepted,
            401 | 403 => SendOutcome::Unauthorized,
            408 | 429 => SendOutcome::Retry,
            400..=499 => SendOutcome::Refused,
            _ => SendOutcome::Retry,
        }
    }

    // The switch is read before every request, because a request can take as long as its
    // timeout.
    fn may_send(&self, captured: &CapturedReport) -> bool {
        self.telemetry.is_enabled() || !Self::is_usage(&captured.report)
    }

    // Sends the reports of one kind together and returns those to try again.
    fn deliver(
        &self,
        mut reports: Vec<CapturedReport>,
        send: impl Fn(&[&CapturedReport]) -> SendOutcome,
    ) -> Vec<CapturedReport> {
        reports.retain(|captured| self.may_send(captured));
        if reports.is_empty() {
            return reports;
        }

        let batch: Vec<&CapturedReport> = reports.iter().collect();
        match send(&batch) {
            SendOutcome::Accepted => Vec::new(),
            SendOutcome::Retry => {
                self.failures.fetch_add(1, Ordering::Relaxed);
                reports
            }
            // One bad report must not take the others with it, nor hold them back.
            SendOutcome::Refused if reports.len() > 1 => self.deliver_each(reports, send),
            SendOutcome::Refused | SendOutcome::Unauthorized => {
                self.failures
                    .fetch_add(reports.len() as u64, Ordering::Relaxed);
                Vec::new()
            }
        }
    }

    fn deliver_each(
        &self,
        reports: Vec<CapturedReport>,
        send: impl Fn(&[&CapturedReport]) -> SendOutcome,
    ) -> Vec<CapturedReport> {
        let mut reports = reports.into_iter();
        while let Some(captured) = reports.next() {
            if !self.may_send(&captured) {
                continue;
            }

            let outcome = send(&[&captured]);
            if outcome != SendOutcome::Accepted {
                self.failures.fetch_add(1, Ordering::Relaxed);
            }
            // The service cannot be reached, so the rest wait for the next flush.
            if outcome == SendOutcome::Retry {
                return std::iter::once(captured).chain(reports).collect();
            }
        }
        Vec::new()
    }
}

impl ReportHandler for PostHogHandler {
    fn name(&self) -> &'static str {
        "posthog"
    }

    fn accepts(&self, report: &Report) -> bool {
        match report {
            Report::Log(log) => log.as_log,
            Report::Error(_) => true,
        }
    }

    fn handle(&self, report: &Report) {
        if !self.accepts(report) || (Self::is_usage(report) && !self.telemetry.is_enabled()) {
            return;
        }

        {
            let mut pending = self.pending.lock();
            pending.push_back(CapturedReport::new(
                report.clone(),
                &self.platform_id,
                &self.context,
            ));
            Self::trim(&mut pending);
        }

        if self.fresh.fetch_add(1, Ordering::Relaxed) + 1 >= BATCH_SIZE {
            self.flush();
        }
    }

    // Errors go first: the last flush of a session runs against a deadline.
    fn flush(&self) {
        self.fresh.store(0, Ordering::Relaxed);

        let (errors, logs): (Vec<_>, Vec<_>) = self
            .pending
            .lock()
            .drain(..)
            .partition(|captured| matches!(captured.report, Report::Error(_)));

        let mut kept = self.deliver(errors, |batch| self.send_errors(batch));
        kept.extend(self.deliver(logs, |batch| self.send_logs(batch)));

        // What was not accepted is older than anything that arrived during the send.
        let mut pending = self.pending.lock();
        for captured in kept.into_iter().rev() {
            pending.push_front(captured);
        }
        Self::trim(&mut pending);
    }
}
