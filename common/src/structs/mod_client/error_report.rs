use serde::{Deserialize, Serialize};

/// A failed request or socket, in the form the Java side reads from `bvc_get_last_error`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModClientErrorReport {
    pub kind: String,
    pub host: String,
    pub port: Option<u16>,
    pub message: String,
}
