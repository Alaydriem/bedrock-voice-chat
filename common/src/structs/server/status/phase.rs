use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerPhase {
    Starting,
    Preflight,
    ClaimingName,
    IssuingCertificate,
    Running,
    Failed,
    Stopped,
}
