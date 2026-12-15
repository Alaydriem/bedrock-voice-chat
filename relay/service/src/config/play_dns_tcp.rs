use serde::{Deserialize, Serialize};

use super::error::ConfigError;

// Limits on open TCP connections to the play zone's DNS server. A connection over either
// limit is accepted and closed at once. Per source is counted on the rate limit's prefixes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayDnsTcpConfig {
    #[serde(default = "PlayDnsTcpConfig::default_max_connections")]
    pub max_connections: usize,
    #[serde(default = "PlayDnsTcpConfig::default_max_connections_per_source")]
    pub max_connections_per_source: usize,
}

impl Default for PlayDnsTcpConfig {
    fn default() -> Self {
        Self {
            max_connections: Self::default_max_connections(),
            max_connections_per_source: Self::default_max_connections_per_source(),
        }
    }
}

impl PlayDnsTcpConfig {
    fn default_max_connections() -> usize {
        512
    }

    fn default_max_connections_per_source() -> usize {
        32
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.max_connections == 0 || self.max_connections_per_source == 0 {
            return Err(ConfigError::Parse(
                "play.dns.tcp connection limits must be at least 1".to_string(),
            ));
        }

        if self.max_connections_per_source > self.max_connections {
            return Err(ConfigError::Parse(
                "play.dns.tcp.max_connections_per_source must not exceed max_connections"
                    .to_string(),
            ));
        }

        Ok(())
    }
}
