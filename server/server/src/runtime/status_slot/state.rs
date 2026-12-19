use common::structs::server::{ServerPhase, ServerStatus};

/// What the status slot holds behind its lock.
pub(super) struct SlotState {
    pub(super) status: ServerStatus,
    pub(super) phases_seen: Vec<ServerPhase>,
}
