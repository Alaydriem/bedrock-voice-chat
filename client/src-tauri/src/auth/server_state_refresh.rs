use crate::auth::ServerStateWrites;
use crate::keyring::CredentialStore;
use common::response::auth::AuthStateResponse;
use tauri_plugin_curia::curia;

/// Applies a server state response to the stored credentials.
pub struct ServerStateRefresh;

impl ServerStateRefresh {
    /// Decides which credentials the response replaces.
    ///
    /// A response without a root keeps the stored one.
    pub fn plan(stored_ca: Option<&str>, response: &AuthStateResponse) -> ServerStateWrites {
        let certificate_ca = response
            .certificate_ca
            .as_ref()
            .filter(|ca| Some(ca.as_str()) != stored_ca)
            .cloned();
        let certificate = match (&response.certificate, &response.certificate_key) {
            (Some(cert), Some(key)) => Some((cert.clone(), key.clone())),
            _ => None,
        };
        ServerStateWrites {
            certificate_ca,
            certificate,
        }
    }

    /// Writes the response to the keyring.
    ///
    /// Returns the root and PEM for an API client rebuild, built only from what the keyring
    /// holds after the writes, or `None` when nothing changed or no usable pair exists.
    /// A failed root write keeps the old root; the server sends the root on every state call
    /// while bridged, so the next call plans it again. The certificate and key are written in
    /// one vault seal: a failed write leaves the old pair in place.
    pub fn apply<S: CredentialStore>(
        store: &mut S,
        server_url: &str,
        response: &AuthStateResponse,
    ) -> Option<(String, String)> {
        if let Ok(perms_json) = serde_json::to_string(&response.server_permissions) {
            Self::store(store, server_url, "server_permissions", &perms_json);
        }

        let stored_ca = store.get_credential(server_url, "certificate_ca").ok();
        let writes = Self::plan(stored_ca.as_deref(), response);
        if !writes.needs_api_rebuild() {
            return None;
        }

        let mut pair = match (
            store.get_credential(server_url, "certificate").ok(),
            store.get_credential(server_url, "certificate_key").ok(),
        ) {
            (Some(cert), Some(key)) => Some((cert, key)),
            _ => None,
        };
        if let Some((cert, key)) = &writes.certificate {
            if Self::store_pair(store, server_url, cert, key) {
                pair = Some((cert.clone(), key.clone()));
            }
        }

        let mut ca = stored_ca;
        if let Some(new_ca) = &writes.certificate_ca {
            if Self::store(store, server_url, "certificate_ca", new_ca) {
                ca = Some(new_ca.clone());
            }
        }

        let Some(ca) = ca else {
            curia::warn!("api client not rebuilt after a state refresh", {
                reason: "no root is stored",
            });
            return None;
        };
        let Some((cert, key)) = pair else {
            curia::warn!("api client not rebuilt after a state refresh", {
                reason: "no certificate pair is stored",
            });
            return None;
        };
        Some((ca, format!("{}{}", cert, key)))
    }

    fn store_pair<S: CredentialStore>(
        store: &mut S,
        server_url: &str,
        cert: &str,
        key: &str,
    ) -> bool {
        match store.set_certificate_pair(server_url, cert, key) {
            Ok(()) => true,
            Err(e) => {
                curia::error!("failed to store a refreshed credential", {
                    defect: crate::logging::Defect::KeyringWriteFailed,
                    error: e.to_string(),
                });
                false
            }
        }
    }

    fn store<S: CredentialStore>(store: &mut S, server_url: &str, key: &str, value: &str) -> bool {
        match store.set_credential(server_url, key, value) {
            Ok(()) => true,
            Err(e) => {
                curia::error!("failed to store a refreshed credential", {
                    defect: crate::logging::Defect::KeyringWriteFailed,
                    error: e.to_string(),
                });
                false
            }
        }
    }
}
