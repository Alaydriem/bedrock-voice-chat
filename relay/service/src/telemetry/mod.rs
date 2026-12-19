//! What the registry reports about its own use: one event per request it answers, and its
//! usage and live counts every 15 minutes.

mod event_properties;
mod registry_event;
mod registry_snapshot;
mod registry_telemetry;
mod report_task;
mod request_outcome;
mod sink;
mod snapshot_query;
mod usage_counters;
mod usage_snapshot;

pub use event_properties::RegistryEventProperties;
pub use registry_event::RegistryEvent;
pub use registry_snapshot::RegistrySnapshot;
pub use registry_telemetry::RegistryTelemetry;
pub use report_task::RegistryReportTask;
pub use request_outcome::RequestOutcome;
pub(crate) use sink::TelemetrySink;
pub use snapshot_query::RegistrySnapshotQuery;
pub use usage_counters::RegistryUsageCounters;
pub use usage_snapshot::UsageSnapshot;
