use serde::Serialize;

/// How far one secondary is behind the primary. Keyed by its position in the
/// configuration, never by address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PlaySecondaryFreshness {
    pub index: usize,
    // Primary serial minus the secondary's, by serial arithmetic. `None` until it answers.
    pub serial_lag: Option<u32>,
    // Seconds since it last held the primary's serial. `None` if it never has.
    pub last_in_sync_secs_ago: Option<u64>,
    pub reachable: bool,
}
