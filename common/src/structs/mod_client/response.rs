use serde::{Deserialize, Serialize};

/// The server's answer. Any status, including an error status, is a response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModHttpResponse {
    pub status: u16,
    pub body: String,
}
