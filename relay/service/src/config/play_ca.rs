use serde::{Deserialize, Serialize};

// Where the play intermediate, which signs play certificates, is installed on the host.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayCaConfig {
    // Path to the intermediate certificate, PEM.
    pub intermediate_cert: String,
    // Path to the intermediate's plaintext PKCS#8 PEM key.
    pub intermediate_key: String,
}
