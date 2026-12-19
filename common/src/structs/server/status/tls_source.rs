use serde::{Deserialize, Serialize};

/// Where the server's TLS certificate comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TlsSource {
    Play,
    Acme,
    Manual,
    Enrolled,
}
