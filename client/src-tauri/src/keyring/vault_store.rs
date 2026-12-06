use common::response::LoginResponse;
use common::structs::permission::ServerPermissions;
use tauri_plugin_curia::curia;

use super::service::{
    KEY_CERTIFICATE, KEY_CERTIFICATE_CA, KEY_CERTIFICATE_KEY, KEY_GAME, KEY_GAMERPIC, KEY_GAMERTAG,
    KEY_MINECRAFT_USERNAME, KEY_QUIC_CONNECT_STRING, KEY_SERVER_PERMISSIONS, KEY_VAULT_KEY,
};
use super::key_slot::KeySlot;
use super::{CredentialVault, KeyringEntries, KeyringService, StoredLogin, VaultKey};

/// One server's login across the platform keyring and the vault file: the keyring holds the key,
/// the vault holds the login, and a beta.27 keyring of plain entries moves into the vault on its
/// first read.
pub struct VaultStore<E: KeyringEntries> {
    entries: E,
    vault: CredentialVault,
}

impl<E: KeyringEntries> VaultStore<E> {
    pub fn new(entries: E, vault: CredentialVault) -> Self {
        Self { entries, vault }
    }

    /// Seals `response` under the server's vault key.
    ///
    /// A key is created only when the keyring reports there is none. A keyring that fails to
    /// answer refuses the store and changes nothing, because the key may still be there and
    /// replacing it would orphan the vault it opens. A failed seal deletes a key only when this
    /// call created it.
    pub fn seal(&self, server: &str, response: &LoginResponse) -> Result<(), anyhow::Error> {
        let (key, created) = match self.read_slot(server)? {
            KeySlot::Present(key) => (key, false),
            KeySlot::Missing | KeySlot::Unusable => {
                let key = VaultKey::generate()?;
                self.entries.set(server, KEY_VAULT_KEY, &key.to_base64())?;
                (key, true)
            }
        };

        if let Err(e) = self.vault.seal(server, &key, response) {
            if created {
                let _ = self.entries.delete(server, KEY_VAULT_KEY);
            }
            return Err(e);
        }
        Ok(())
    }

    /// The server's login from the vault, else from a beta.27 keyring, which is moved into the
    /// vault when every entry was read.
    pub fn load(&self, server: &str) -> Result<StoredLogin, anyhow::Error> {
        match self.read_slot(server)? {
            KeySlot::Present(key) => {
                if let Some(response) = self.vault.open(server, &key)? {
                    return Ok(StoredLogin {
                        response,
                        complete: true,
                    });
                }
            }
            KeySlot::Missing | KeySlot::Unusable => {
                if self.vault.exists(server) {
                    anyhow::bail!("The credential vault key is missing from the keyring");
                }
            }
        }

        let legacy = self.load_legacy(server)?;
        if !legacy.complete {
            return Ok(legacy);
        }

        match self.seal(server, &legacy.response) {
            Ok(()) => self.clear_legacy(server),
            Err(e) => {
                curia::warn!("could not move the beta.27 keyring into the vault", {
                    defect: crate::logging::Defect::KeyringWriteFailed,
                    error: e.to_string(),
                });
            }
        }
        Ok(legacy)
    }

    /// Removes the vault, its key and every beta.27 entry.
    pub fn delete(&self, server: &str) {
        if let Err(e) = self.vault.remove(server) {
            curia::warn!("could not remove the credential vault", { error: e.to_string() });
        }
        let _ = self.entries.delete(server, KEY_VAULT_KEY);
        self.clear_legacy(server);
    }

    pub fn clear_legacy(&self, server: &str) {
        for key in KeyringService::DELETED_KEYS {
            let _ = self.entries.delete(server, key);
        }
    }

    pub fn has_legacy(&self, server: &str) -> bool {
        KeyringService::DELETED_KEYS
            .iter()
            .any(|key| matches!(self.entries.get(server, key), Ok(Some(_))))
    }

    pub fn has_vault(&self, server: &str) -> bool {
        self.vault.exists(server)
    }

    fn read_slot(&self, server: &str) -> Result<KeySlot, anyhow::Error> {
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

    fn required(&self, server: &str, key: &str) -> Result<String, anyhow::Error> {
        self.entries.get(server, key)?.ok_or_else(|| {
            anyhow::anyhow!("Failed to get keyring password for {}: not found", key)
        })
    }

    // `None` for an entry that does not exist. An entry that could not be read marks the login
    // incomplete, so the move to the vault waits for a read that works.
    fn optional(&self, server: &str, key: &str, complete: &mut bool) -> Option<String> {
        match self.entries.get(server, key) {
            Ok(value) => value,
            Err(e) => {
                *complete = false;
                curia::warn!("a beta.27 keyring entry could not be read, so its move waits", {
                    credential: key.to_string(),
                    error: e.to_string(),
                });
                None
            }
        }
    }

    fn load_legacy(&self, server: &str) -> Result<StoredLogin, anyhow::Error> {
        let gamerpic = self.required(server, KEY_GAMERPIC)?;
        let gamertag = self.required(server, KEY_GAMERTAG)?;
        let certificate = self.required(server, KEY_CERTIFICATE)?;
        let certificate_key = self.required(server, KEY_CERTIFICATE_KEY)?;
        let certificate_ca = self.required(server, KEY_CERTIFICATE_CA)?;
        let quic_connect_string = self.required(server, KEY_QUIC_CONNECT_STRING)?;

        let mut complete = true;

        let server_permissions: Option<ServerPermissions> = self
            .optional(server, KEY_SERVER_PERMISSIONS, &mut complete)
            .and_then(|s| serde_json::from_str(&s).ok());

        let minecraft_username = self.optional(server, KEY_MINECRAFT_USERNAME, &mut complete);

        // Absent for any identity stored before the game was part of a login response.
        // None is honest there — the keyring genuinely does not know — and the next
        // successful login writes it.
        let game = self
            .optional(server, KEY_GAME, &mut complete)
            .and_then(|s| serde_json::from_str(&s).ok());

        Ok(StoredLogin {
            response: LoginResponse {
                gamerpic,
                gamertag,
                certificate,
                certificate_key,
                certificate_ca,
                quic_connect_string,
                server_permissions,
                minecraft_username,
                game,
            },
            complete,
        })
    }
}
