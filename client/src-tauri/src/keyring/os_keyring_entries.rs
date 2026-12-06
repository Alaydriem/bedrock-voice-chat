use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use tauri::AppHandle;
use tauri_plugin_keyring::{CredentialType, CredentialValue, KeyringExt};

use super::{KeyringEntries, KeyringError};

/// The operating system's keyring, reached through the keyring plugin.
pub struct OsKeyringEntries {
    app_handle: AppHandle,
}

impl OsKeyringEntries {
    pub fn new(app_handle: AppHandle) -> Self {
        Self { app_handle }
    }

    pub(crate) fn make_key(server: &str, key: &str) -> String {
        BASE64.encode(format!("{}/{}", server, key))
    }
}

impl KeyringEntries for OsKeyringEntries {
    fn get(&self, server: &str, key: &str) -> Result<Option<String>, KeyringError> {
        match self
            .app_handle
            .keyring()
            .get(&Self::make_key(server, key), CredentialType::Password)
        {
            Ok(CredentialValue::Password(password)) => Ok(Some(password)),
            Ok(_) => Err(KeyringError::UnexpectedCredentialType {
                key: key.to_string(),
            }),
            // keyring-core's `NoEntry`, which the plugin maps to this variant, is the one answer
            // that means the entry does not exist.
            Err(tauri_plugin_keyring::Error::EntryNotFound) => Ok(None),
            Err(e) => Err(KeyringError::Get {
                key: key.to_string(),
                error: e,
            }),
        }
    }

    fn set(&self, server: &str, key: &str, value: &str) -> Result<(), KeyringError> {
        self.app_handle
            .keyring()
            .set(
                &Self::make_key(server, key),
                CredentialType::Password,
                CredentialValue::Password(value.to_string()),
            )
            .map_err(|e| KeyringError::Set {
                key: key.to_string(),
                error: e,
            })
    }

    fn delete(&self, server: &str, key: &str) -> Result<(), KeyringError> {
        self.app_handle
            .keyring()
            .delete(&Self::make_key(server, key), CredentialType::Password)
            .map_err(|e| KeyringError::Delete {
                key: key.to_string(),
                error: e,
            })
    }
}
