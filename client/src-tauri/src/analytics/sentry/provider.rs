use async_trait::async_trait;

use crate::analytics::AnalyticsLevel;
use crate::analytics::dtos::QueuedEvent;
use crate::analytics::provider::AnalyticsProvider;
use crate::logging::Telemetry;

pub struct Provider;

impl Provider {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl AnalyticsProvider for Provider {
    fn handles_batches(&self) -> bool {
        false
    }

    fn set_tag(&self, key: &str, value: &str) {
        sentry::configure_scope(|scope| {
            scope.set_tag(key, value);
        });
    }

    fn clear_tag(&self, key: &str) {
        sentry::configure_scope(|scope| {
            scope.remove_tag(key);
        });
    }

    // `SentryEnricher` reads the shared `PlatformId` on every send, so there is no user to set
    // on a scope.
    fn set_user(&self, _user_id: &str) {}

    fn breadcrumb(&self, category: &str, message: &str, level: AnalyticsLevel) {
        sentry::add_breadcrumb(sentry::Breadcrumb {
            category: Some(category.to_string()),
            message: Some(message.to_string()),
            level: level.into(),
            ..Default::default()
        });
    }

    async fn send_batch(
        &self,
        _events: &[QueuedEvent],
        _install_id: &str,
        _session_id: &str,
        _telemetry: &Telemetry,
    ) -> Result<(), anyhow::Error> {
        Ok(())
    }
}
