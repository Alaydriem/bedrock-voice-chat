pub mod phase;
pub mod preflight;
pub mod tls_source;

pub use phase::ServerPhase;
pub use preflight::PreflightStatus;
pub use tls_source::TlsSource;

use serde::{Deserialize, Serialize};

/// What an embedded server is doing, for `/bvc status` and the mod's console lines.
///
/// A field is `None` when it does not apply to the current phase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerStatus {
    pub phase: ServerPhase,
    pub version: String,
    pub protocol: String,
    pub tls_source: TlsSource,
    pub play_name: Option<String>,
    pub connect: Option<String>,
    // The declared play address, else the one the registry reported this boot.
    pub address: Option<String>,
    pub tcp_port: u16,
    pub quic_port: u16,
    // RFC 3339.
    pub certificate_expires: Option<String>,
    pub players_connected: Option<i64>,
    pub preflight: Option<PreflightStatus>,
    pub reason: Option<String>,
    pub help_url: Option<String>,
}
