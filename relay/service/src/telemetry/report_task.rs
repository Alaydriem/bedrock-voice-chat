use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::curia;
use sea_orm::DatabaseConnection;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::{RegistryEvent, RegistrySnapshotQuery, RegistryTelemetry};
use crate::play::PlayFreshnessBoard;

/// Every 15 minutes: what the registry did since the last report, then its live counts.
pub struct RegistryReportTask;

impl RegistryReportTask {
    pub const INTERVAL: Duration = Duration::from_secs(15 * 60);

    pub fn spawn(
        telemetry: Arc<RegistryTelemetry>,
        conn: Arc<DatabaseConnection>,
        secondaries: Option<Arc<PlayFreshnessBoard>>,
        cancel: CancellationToken,
    ) -> JoinHandle<()> {
        tokio::spawn(async move {
            if !telemetry.is_enabled() {
                return;
            }
            let mut tick = tokio::time::interval_at(
                tokio::time::Instant::now() + Self::INTERVAL,
                Self::INTERVAL,
            );
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    _ = tick.tick() => Self::report(&telemetry, conn.as_ref(), secondaries.as_deref()).await,
                }
            }
        })
    }

    /// One report: the usage since the last one, then the live counts.
    pub async fn report(
        telemetry: &RegistryTelemetry,
        conn: &DatabaseConnection,
        secondaries: Option<&PlayFreshnessBoard>,
    ) {
        telemetry.record_aggregate(RegistryEvent::Usage(telemetry.usage().take()));
        match RegistrySnapshotQuery::run(conn, Self::now()).await {
            Ok(mut snapshot) => {
                snapshot.secondaries = secondaries.map(PlayFreshnessBoard::snapshot).unwrap_or_default();
                telemetry.record_aggregate(RegistryEvent::Snapshot(snapshot));
            }
            Err(e) => curia::warn!("Registry snapshot query failed", { "error": e.to_string() }),
        }
    }

    fn now() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs() as i64)
            .unwrap_or_default()
    }
}
