use time::OffsetDateTime;

/// How long the P-256 bridge certificate and the legacy trust root stay in service, counted
/// from the creation of the ML-DSA-87 root.
pub struct BridgeSchedule;

impl BridgeSchedule {
    pub const LIFETIME_SECS: i64 = 15 * 86_400;

    // The bridge outlives the retirement so a client that fetched it just before is not cut off.
    const GRACE_SECS: i64 = 2 * 86_400;

    pub fn retires_at(root_created_at: i64) -> i64 {
        root_created_at.saturating_add(Self::LIFETIME_SECS)
    }

    pub fn is_due(root_created_at: i64, now: i64) -> bool {
        now >= Self::retires_at(root_created_at)
    }

    /// The bridge's expiry. A timestamp outside the representable range yields the epoch, which
    /// makes the bridge unusable rather than endless.
    pub fn bridge_not_after(root_created_at: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(
            Self::retires_at(root_created_at).saturating_add(Self::GRACE_SECS),
        )
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
    }
}
