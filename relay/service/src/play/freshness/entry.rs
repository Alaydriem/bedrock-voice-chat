use std::time::Instant;

/// What the board holds for one secondary.
#[derive(Clone, Copy, Default)]
pub(super) struct FreshnessEntry {
    pub(super) serial_lag: Option<u32>,
    pub(super) last_in_sync: Option<Instant>,
    pub(super) reachable: bool,
}
