use crate::analytics::AnalyticsService;
use std::sync::Arc;
use tokio::sync::Mutex;

// Applies the person's answer about usage data.
pub struct TelemetryPreference {
    analytics: Arc<AnalyticsService>,
    // A lock of its own, so that an answer never waits behind a server request.
    turn: Mutex<()>,
}

impl TelemetryPreference {
    pub fn new(analytics: Arc<AnalyticsService>) -> Self {
        Self {
            analytics,
            turn: Mutex::new(()),
        }
    }

    // "No" takes effect even when it cannot be saved. "Yes" waits for the save. Presses take
    // turns, so that the last one wins.
    pub async fn choose(
        &self,
        share: bool,
        save: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let _turn = self.turn.lock().await;
        if !share {
            self.analytics.set_choice(false);
        }
        save()?;
        self.analytics.set_choice(share);
        Ok(())
    }
}
