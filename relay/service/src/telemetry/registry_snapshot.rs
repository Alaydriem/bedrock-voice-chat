use serde::Serialize;

use crate::play::PlaySecondaryFreshness;

/// The registry's live counts at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RegistrySnapshot {
    pub play_names_held: u64,
    pub enrolled_names_held: u64,
    // Nodes whose latest successful play issuance has not expired. Issuances recorded
    // before expiry was stored are not counted.
    pub play_certificates_valid: u64,
    pub play_nodes_checked_in_24h: u64,
    pub play_nodes_checked_in_7d: u64,
    // Each configured play-zone secondary, by position.
    pub secondaries: Vec<PlaySecondaryFreshness>,
}
