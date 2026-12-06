use common::Game;
use common::response::LoginResponse;
use common::structs::permission::ServerPermissions;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};
use tauri_plugin_curia::curia;
use tauri_plugin_keyring::KeyringExt;

use super::{
    CredentialVault, KeyringError, KeyringFault, OsKeyringEntries, StoredRecord, VaultStore,
};

pub(super) const KEY_GAMERPIC: &str = "gamerpic";
pub(super) const KEY_GAMERTAG: &str = "gamertag";
pub(super) const KEY_CERTIFICATE: &str = "certificate";
pub(super) const KEY_CERTIFICATE_KEY: &str = "certificate_key";
pub(super) const KEY_CERTIFICATE_CA: &str = "certificate_ca";
pub(super) const KEY_QUIC_CONNECT_STRING: &str = "quic_connect_string";
pub(super) const KEY_SERVER_PERMISSIONS: &str = "server_permissions";
pub(super) const KEY_MINECRAFT_USERNAME: &str = "minecraft_username";
pub(super) const KEY_GAME: &str = "game";
pub(super) const KEY_VAULT_KEY: &str = "vault_key";

pub struct KeyringService {
    app_handle: AppHandle,
    cache: HashMap<String, LoginResponse>,
    // When each server's certificate stops being valid. The parse that produces it is the
    // expensive half and its answer never changes; whether the certificate has expired changes
    // with the clock, so only that is recomputed.
    cert_expiry: HashMap<String, i64>,
    data_dir: OnceLock<PathBuf>,
}

impl KeyringService {
    const STORE_FILE: &'static str = "store.json";

    /// Keys a prior keyring entry set held and nothing reads. Logout and the next login remove
    /// them.
    pub const RETIRED_KEYS: [&'static str; 2] = ["keypair", "signature"];

    /// Every plain keyring entry a prior client wrote, which logout deletes: the per-field keys,
    /// then the retired ones.
    pub const DELETED_KEYS: &'static [&'static str] = &[
        KEY_GAMERPIC,
        KEY_GAMERTAG,
        KEY_CERTIFICATE,
        KEY_CERTIFICATE_KEY,
        KEY_CERTIFICATE_CA,
        KEY_QUIC_CONNECT_STRING,
        KEY_SERVER_PERMISSIONS,
        KEY_MINECRAFT_USERNAME,
        KEY_GAME,
        Self::RETIRED_KEYS[0],
        Self::RETIRED_KEYS[1],
    ];

    pub fn new(app_handle: AppHandle) -> Self {
        Self {
            app_handle,
            cache: HashMap::new(),
            cert_expiry: HashMap::new(),
            data_dir: OnceLock::new(),
        }
    }

    pub fn initialize(&self) -> Result<(), KeyringError> {
        let identifier = self.app_handle.config().identifier.clone();
        let service_name = format!("{}-servers", identifier);
        self.app_handle
            .keyring()
            .initialize_service(service_name)
            .map_err(|e| KeyringError::Initialize { error: e })
    }

    /// Write one server's credentials, or leave the previous ones as they were.
    ///
    /// The whole login is one encrypted file, replaced atomically, so a failure leaves the
    /// previous identity readable and the in-memory cache untouched. A vault key written for
    /// this call alone is removed again, so a failed first login leaves nothing behind.
    ///
    /// The error is prefixed with the fault code the error route renders, so the webview
    /// classifies on a code this crate owns rather than on a platform message.
    pub fn store_credentials(
        &mut self,
        server: &str,
        response: &LoginResponse,
    ) -> Result<(), KeyringError> {
        let store = self.store().map_err(Self::labelled)?;
        store.seal(server, response).map_err(Self::labelled)?;
        store.clear_prior::<LoginResponse>(server);

        self.cache.insert(server.to_string(), response.clone());
        self.cert_expiry.remove(server);
        Ok(())
    }

    /// The server a launch will ask about, or `None` when there is nothing saved.
    ///
    /// `current_server` first, because a client with several saved servers reads credentials for
    /// whichever one it opens; the single entry is the fallback for an install that has never
    /// recorded a current one.
    fn launch_server(app: &AppHandle) -> Option<String> {
        use tauri_plugin_store::StoreExt;

        let store = app.store(Self::STORE_FILE).ok()?;

        if let Some(current) = store
            .get("current_server")
            .and_then(|v| v.as_str().map(str::to_string))
        {
            return Some(current);
        }

        store
            .get("server_list")
            .and_then(|v| v.as_array().cloned())
            .and_then(|list| list.first().cloned())
            .and_then(|entry| entry.get("server")?.as_str().map(str::to_string))
    }

    /// Read one server's credentials so the platform keystore initialises off the launch path.
    ///
    /// On Android the first touch of the keystore costs hundreds of milliseconds whatever is
    /// read, and it lands in the launch route with the webview already waiting on it. Started
    /// here it overlaps with the bundle parse instead, and the read fills the cache the launch
    /// route then hits.
    ///
    /// Absent credentials are the expected first-run state, so a failure is logged at debug and
    /// otherwise ignored.
    ///
    /// Goes through the managed service rather than a private instance, so the launch route gets
    /// a cache hit instead of a second keystore lookup.
    pub async fn warm(app: AppHandle) {
        let Some(server) = Self::launch_server(&app) else {
            return;
        };

        let state = app.state::<tauri::async_runtime::Mutex<Self>>();
        if let Err(e) = state.lock().await.get_credentials(&server) {
            curia::debug!("keyring warm-up read failed", {
                connected_server: server.to_string(),
                error: e.to_string(),
            });
        }
    }

    /// One server's credentials, from the cache, else the vault.
    ///
    /// A client with a prior keyring entry set has per-field keyring entries and no vault. The
    /// first read moves them into the vault and removes the plain entries.
    pub fn get_credentials(&mut self, server: &str) -> Result<LoginResponse, KeyringError> {
        if let Some(cached) = self.cache.get(server) {
            return Ok(cached.clone());
        }

        let stored = self.store()?.load::<LoginResponse>(server)?;
        if stored.complete {
            self.cache.insert(server.to_string(), stored.record.clone());
        }
        Ok(stored.record)
    }

    pub fn get_credential(&mut self, server: &str, key: &str) -> Result<String, KeyringError> {
        let response = self.get_credentials(server)?;
        Self::extract_field(&response, key).ok_or_else(|| KeyringError::NoStoredValue {
            key: key.to_string(),
        })
    }

    /// Change one field of the stored login: read the vault, change the field, seal the result.
    pub fn set_credential(
        &mut self,
        server: &str,
        key: &str,
        value: &str,
    ) -> Result<(), KeyringError> {
        self.set_fields(server, &[(key, value)])
    }

    /// Replace the certificate and its key in one vault seal, so a crash never leaves one
    /// without the other.
    pub fn set_certificate_pair(
        &mut self,
        server: &str,
        certificate: &str,
        certificate_key: &str,
    ) -> Result<(), KeyringError> {
        self.set_fields(
            server,
            &[
                (KEY_CERTIFICATE, certificate),
                (KEY_CERTIFICATE_KEY, certificate_key),
            ],
        )
    }

    fn set_fields(&mut self, server: &str, fields: &[(&str, &str)]) -> Result<(), KeyringError> {
        let StoredRecord {
            record: mut response,
            complete,
        } = match self.cache.get(server) {
            Some(cached) => StoredRecord {
                record: cached.clone(),
                complete: true,
            },
            None => self.store()?.load::<LoginResponse>(server)?,
        };
        if !complete {
            return Err(KeyringError::PartialRead);
        }
        for (key, value) in fields {
            Self::apply_field(&mut response, key, value)?;
        }
        self.store()?.seal(server, &response)?;

        self.cache.insert(server.to_string(), response);
        self.cert_expiry.remove(server);
        Ok(())
    }

    pub fn is_certificate_expired(&mut self, server: &str) -> Result<bool, KeyringError> {
        let not_after = match self.cert_expiry.get(server) {
            Some(not_after) => *not_after,
            None => {
                let cert_pem = self.get_credential(server, KEY_CERTIFICATE)?;
                let not_after = super::CertificateValidator::not_after(&cert_pem)
                    .map_err(KeyringError::Certificate)?;
                self.cert_expiry.insert(server.to_string(), not_after);
                not_after
            }
        };

        Ok(not_after <= chrono::Utc::now().timestamp())
    }

    pub fn delete_credentials(&mut self, server: &str) -> Result<(), KeyringError> {
        if let Ok(store) = self.store() {
            store.delete::<LoginResponse>(server);
        }

        self.cache.remove(server);
        self.cert_expiry.remove(server);
        Ok(())
    }

    /// Forget the in-memory copy, so the next read comes from the vault.
    pub fn drop_cached(&mut self, server: &str) {
        self.cache.remove(server);
        self.cert_expiry.remove(server);
    }

    /// Whether `server` has a vault file on this device.
    pub fn has_vault(&self, server: &str) -> bool {
        self.store().map(|s| s.has_vault(server)).unwrap_or(false)
    }

    /// Whether any prior plain entry for `server` is still in the OS keyring.
    pub fn has_legacy_entries(&self, server: &str) -> bool {
        self.store()
            .map(|s| s.has_prior::<LoginResponse>(server))
            .unwrap_or(false)
    }

    // The vault files sit in the directory that holds `store.json`, resolved the way the store
    // plugin resolves it. The directory is read lazily: on Android the data directory needs the activity,
    // which a plugin's setup does not have yet. The first successful answer is kept, because
    // each lookup is a JNI call; a failed lookup is not kept, so the next call asks again.
    fn store(&self) -> Result<VaultStore<OsKeyringEntries>, KeyringError> {
        let dir = match self.data_dir.get() {
            Some(dir) => dir.clone(),
            None => {
                let store_path =
                    tauri_plugin_store::resolve_store_path(&self.app_handle, Self::STORE_FILE)
                        .map_err(|e| KeyringError::StoreDir { error: e })?;
                let resolved = store_path
                    .parent()
                    .ok_or(KeyringError::StoreDirMissing)?
                    .to_path_buf();
                self.data_dir.get_or_init(|| resolved).clone()
            }
        };
        Ok(VaultStore::new(
            OsKeyringEntries::new(self.app_handle.clone()),
            CredentialVault::new(dir),
        ))
    }

    fn labelled(e: KeyringError) -> KeyringError {
        let message = e.to_string();
        KeyringError::Labelled {
            label: KeyringFault::label(&message),
            message,
        }
    }

    fn extract_field(response: &LoginResponse, key: &str) -> Option<String> {
        match key {
            KEY_GAMERPIC => Some(response.gamerpic.clone()),
            KEY_GAMERTAG => Some(response.gamertag.clone()),
            KEY_CERTIFICATE => Some(response.certificate.clone()),
            KEY_CERTIFICATE_KEY => Some(response.certificate_key.clone()),
            KEY_CERTIFICATE_CA => Some(response.certificate_ca.clone()),
            KEY_QUIC_CONNECT_STRING => Some(response.quic_connect_string.clone()),
            KEY_SERVER_PERMISSIONS => response
                .server_permissions
                .as_ref()
                .and_then(|p| serde_json::to_string(p).ok()),
            KEY_MINECRAFT_USERNAME => response.minecraft_username.clone(),
            KEY_GAME => response
                .game
                .as_ref()
                .and_then(|g| serde_json::to_string(g).ok()),
            _ => None,
        }
    }

    fn apply_field(
        response: &mut LoginResponse,
        key: &str,
        value: &str,
    ) -> Result<(), KeyringError> {
        match key {
            KEY_GAMERPIC => response.gamerpic = value.to_string(),
            KEY_GAMERTAG => response.gamertag = value.to_string(),
            KEY_CERTIFICATE => response.certificate = value.to_string(),
            KEY_CERTIFICATE_KEY => response.certificate_key = value.to_string(),
            KEY_CERTIFICATE_CA => response.certificate_ca = value.to_string(),
            KEY_QUIC_CONNECT_STRING => response.quic_connect_string = value.to_string(),
            KEY_SERVER_PERMISSIONS => {
                response.server_permissions = Some(serde_json::from_str::<ServerPermissions>(value)?);
            }
            KEY_MINECRAFT_USERNAME => response.minecraft_username = Some(value.to_string()),
            KEY_GAME => response.game = Some(serde_json::from_str::<Game>(value)?),
            _ => {
                return Err(KeyringError::NotStoredCredential {
                    key: key.to_string(),
                });
            }
        }
        Ok(())
    }
}

impl super::CredentialStore for KeyringService {
    fn get_credential(&mut self, server: &str, key: &str) -> Result<String, anyhow::Error> {
        KeyringService::get_credential(self, server, key).map_err(anyhow::Error::from)
    }

    fn set_credential(
        &mut self,
        server: &str,
        key: &str,
        value: &str,
    ) -> Result<(), anyhow::Error> {
        KeyringService::set_credential(self, server, key, value).map_err(anyhow::Error::from)
    }

    fn set_certificate_pair(
        &mut self,
        server: &str,
        certificate: &str,
        certificate_key: &str,
    ) -> Result<(), anyhow::Error> {
        KeyringService::set_certificate_pair(self, server, certificate, certificate_key)
            .map_err(anyhow::Error::from)
    }
}
