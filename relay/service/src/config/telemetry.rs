use serde::{Deserialize, Serialize};

// Where the registry reports its use. The key must be the PostHog project the servers
// report to, so a server's own events and the registry's events about it can be joined.
#[derive(Clone, Serialize, Deserialize)]
pub struct TelemetryConfig {
    pub posthog_key: String,
    #[serde(default = "TelemetryConfig::default_host")]
    pub host: String,
}

impl TelemetryConfig {
    fn default_host() -> String {
        "https://us.i.posthog.com".to_string()
    }
}

// The key never appears in a log line through a stray `{:?}`.
impl std::fmt::Debug for TelemetryConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelemetryConfig")
            .field("posthog_key", &"<redacted>")
            .field("host", &self.host)
            .finish()
    }
}
