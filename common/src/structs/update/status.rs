use serde::{Deserialize, Serialize};

/// The running version, and the released version that is newer than it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub current: String,
    /// `None` when the running version is the newest release on its channel.
    pub latest: Option<String>,
}
