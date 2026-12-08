/// Whether an audio frame is in order for its speaker, given the last timestamp accepted from
/// that speaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameOrder {
    /// Older than or equal to the last accepted frame.
    Reject,
    Accept,
    /// Accepted, but further ahead of the last accepted frame than `LARGE_JUMP_FORWARD_MS`.
    AcceptAfterJump { delta_ms: i64 },
}

impl FrameOrder {
    pub const LARGE_JUMP_FORWARD_MS: i64 = 3_000;

    pub fn decide(last_seen: Option<i64>, ts: i64) -> Self {
        let Some(prev) = last_seen else {
            return Self::Accept;
        };

        if ts <= prev {
            return Self::Reject;
        }

        let delta_ms = ts - prev;
        if delta_ms > Self::LARGE_JUMP_FORWARD_MS {
            Self::AcceptAfterJump { delta_ms }
        } else {
            Self::Accept
        }
    }
}
