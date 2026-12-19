use std::sync::Mutex;

use common::structs::analytics::posthog::CaptureEvent;
use tokio::sync::mpsc;

use super::RegistryEventProperties;

/// Where captured registry events go.
pub(crate) enum TelemetrySink {
    // No telemetry block: nothing is captured.
    Off,
    PostHog(mpsc::Sender<CaptureEvent<RegistryEventProperties>>),
    // Kept in memory, for tests that read what would have been sent.
    Recording(Mutex<Vec<CaptureEvent<RegistryEventProperties>>>),
}
