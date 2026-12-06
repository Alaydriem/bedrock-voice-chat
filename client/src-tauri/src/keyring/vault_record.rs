use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{KeyringEntries, KeyringError, PriorEntries};

/// A value a `VaultStore` seals into a server's vault.
///
/// A client before the vault kept the same value as plain keyring entries, one per field.
/// `PRIOR_KEYS` names those entries and `from_prior_entries` rebuilds the value from them, so
/// the first read moves them into the vault.
pub trait VaultRecord: Serialize + DeserializeOwned {
    /// Every plain keyring entry a prior client wrote for this value. The move into the vault,
    /// and logout, delete them.
    const PRIOR_KEYS: &'static [&'static str];

    fn from_prior_entries<E: KeyringEntries>(
        entries: &PriorEntries<'_, E>,
    ) -> Result<Self, KeyringError>;
}
