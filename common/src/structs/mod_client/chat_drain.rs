use serde::{Deserialize, Serialize};

use super::ModChatSocketState;

/// The text frames received since the last drain, and the socket's state after them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModChatDrain {
    pub frames: Vec<String>,
    pub state: ModChatSocketState,
}
