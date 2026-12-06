use tauri_plugin_curia::curia;

use super::key_slot::KeySlot;
use super::service::KEY_VAULT_KEY;
use super::{
    CredentialVault, KeyringEntries, KeyringError, PriorEntries, StoredRecord, VaultKey,
    VaultRecord,
};

/// One server's stored value across the platform keyring and the vault file: the keyring holds
/// the key, the vault holds the value, and prior keyring entries move into the vault on their
/// first read.
pub struct VaultStore<E: KeyringEntries> {
    entries: E,
    vault: CredentialVault,
}

impl<E: KeyringEntries> VaultStore<E> {
    pub fn new(entries: E, vault: CredentialVault) -> Self {
        Self { entries, vault }
    }

    /// Seals `record` under the server's vault key.
    ///
    /// A key is created only when the keyring reports there is none. A keyring that fails to
    /// answer refuses the store and changes nothing, because the key may still be there and
    /// replacing it would orphan the vault it opens. A failed seal deletes a key only when this
    /// call created it.
    pub fn seal<T: VaultRecord>(&self, server: &str, record: &T) -> Result<(), KeyringError> {
        let (key, created) = match self.read_slot(server)? {
            KeySlot::Present(key) => (key, false),
            KeySlot::Missing | KeySlot::Unusable => {
                let key = VaultKey::generate()?;
                self.entries.set(server, KEY_VAULT_KEY, &key.to_base64())?;
                (key, true)
            }
        };

        if let Err(e) = self.vault.seal(server, &key, record) {
            if created {
                let _ = self.entries.delete(server, KEY_VAULT_KEY);
            }
            return Err(e);
        }
        Ok(())
    }

    /// The server's value from the vault, else from prior keyring entries, which are moved into
    /// the vault when every entry was read.
    pub fn load<T: VaultRecord>(&self, server: &str) -> Result<StoredRecord<T>, KeyringError> {
        match self.read_slot(server)? {
            KeySlot::Present(key) => {
                if let Some(record) = self.vault.open(server, &key)? {
                    return Ok(StoredRecord {
                        record,
                        complete: true,
                    });
                }
            }
            KeySlot::Missing | KeySlot::Unusable => {
                if self.vault.exists(server) {
                    return Err(KeyringError::VaultKeyMissing);
                }
            }
        }

        let prior = PriorEntries::new(&self.entries, server);
        let record = T::from_prior_entries(&prior)?;
        let stored = StoredRecord {
            record,
            complete: prior.is_complete(),
        };
        if !stored.complete {
            return Ok(stored);
        }

        match self.seal(server, &stored.record) {
            Ok(()) => self.clear_prior::<T>(server),
            Err(e) => {
                curia::warn!("could not move the prior keyring entries into the vault", {
                    defect: crate::logging::Defect::KeyringWriteFailed,
                    error: e.to_string(),
                });
            }
        }
        Ok(stored)
    }

    /// Removes the vault, its key and every prior entry.
    pub fn delete<T: VaultRecord>(&self, server: &str) {
        if let Err(e) = self.vault.remove(server) {
            curia::warn!("could not remove the credential vault", { error: e.to_string() });
        }
        let _ = self.entries.delete(server, KEY_VAULT_KEY);
        self.clear_prior::<T>(server);
    }

    pub fn clear_prior<T: VaultRecord>(&self, server: &str) {
        for key in T::PRIOR_KEYS {
            let _ = self.entries.delete(server, key);
        }
    }

    pub fn has_prior<T: VaultRecord>(&self, server: &str) -> bool {
        T::PRIOR_KEYS
            .iter()
            .any(|key| matches!(self.entries.get(server, key), Ok(Some(_))))
    }

    pub fn has_vault(&self, server: &str) -> bool {
        self.vault.exists(server)
    }

    fn read_slot(&self, server: &str) -> Result<KeySlot, KeyringError> {
        match self.entries.get(server, KEY_VAULT_KEY)? {
            None => Ok(KeySlot::Missing),
            Some(encoded) => match VaultKey::from_base64(&encoded) {
                Ok(key) => Ok(KeySlot::Present(key)),
                Err(e) => {
                    curia::warn!("the stored vault key is unusable", { error: e.to_string() });
                    Ok(KeySlot::Unusable)
                }
            },
        }
    }
}
