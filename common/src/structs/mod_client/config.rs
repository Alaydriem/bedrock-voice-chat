use serde::{Deserialize, Serialize};

/// The server a mod's client talks to, as the operator wrote it in `bvc-server`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModClientConfig {
    pub server: String,
    pub access_token: String,
}
