use serde::{Deserialize, Serialize};

/// One HTTP request from a mod. `path` starts with `/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModHttpRequest {
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub accept: Option<String>,
    #[serde(default)]
    pub content_type: Option<String>,
}
