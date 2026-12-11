use serde::{Deserialize, Serialize};

use super::ModClientErrorReport;

/// Whether the chat socket is still usable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ModChatSocketState {
    Open,
    Closed,
    Failed { error: ModClientErrorReport },
}
