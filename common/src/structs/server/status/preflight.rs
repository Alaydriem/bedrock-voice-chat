use serde::{Deserialize, Serialize};

/// The last play preflight attempt of this boot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreflightStatus {
    // Counted attempts so far.
    pub attempt: u32,
    pub max: u32,
    // A `PlayPreflightOutcome::kind()` value, or `RegistryError` / `RegistryTimeout`.
    pub last_outcome: Option<String>,
    // The TCP port the registry probed. Differs from the listen port when
    // `server.enrollment.port` names a proxy's port.
    pub probed_port: Option<u16>,
    pub retry_in_secs: Option<u64>,
    // Whether `last_outcome` counted toward `max`.
    pub counted: bool,
}
