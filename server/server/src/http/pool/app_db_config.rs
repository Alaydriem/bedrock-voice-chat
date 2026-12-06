use serde::{Deserialize, Serialize};

/// Connection settings for the application database, read from the figment key `databases.app`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppDbConfig {
    pub url: String,
    pub min_connections: Option<u32>,
    pub max_connections: u32,
    pub connect_timeout: u64,
    pub idle_timeout: Option<u64>,
    pub sqlx_logging: bool,
}
