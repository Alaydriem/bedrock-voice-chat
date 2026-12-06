use common::response::LoginResponse;
use common::structs::permission::ServerPermissions;

use super::service::{
    KEY_CERTIFICATE, KEY_CERTIFICATE_CA, KEY_CERTIFICATE_KEY, KEY_GAME, KEY_GAMERPIC, KEY_GAMERTAG,
    KEY_MINECRAFT_USERNAME, KEY_QUIC_CONNECT_STRING, KEY_SERVER_PERMISSIONS,
};
use super::{KeyringEntries, KeyringError, KeyringService, PriorEntries, VaultRecord};

impl VaultRecord for LoginResponse {
    const PRIOR_KEYS: &'static [&'static str] = KeyringService::DELETED_KEYS;

    fn from_prior_entries<E: KeyringEntries>(
        entries: &PriorEntries<'_, E>,
    ) -> Result<Self, KeyringError> {
        let gamerpic = entries.required(KEY_GAMERPIC)?;
        let gamertag = entries.required(KEY_GAMERTAG)?;
        let certificate = entries.required(KEY_CERTIFICATE)?;
        let certificate_key = entries.required(KEY_CERTIFICATE_KEY)?;
        let certificate_ca = entries.required(KEY_CERTIFICATE_CA)?;
        let quic_connect_string = entries.required(KEY_QUIC_CONNECT_STRING)?;

        let server_permissions: Option<ServerPermissions> = entries
            .optional(KEY_SERVER_PERMISSIONS)
            .and_then(|s| serde_json::from_str(&s).ok());

        let minecraft_username = entries.optional(KEY_MINECRAFT_USERNAME);

        // Absent for any identity stored before the game was part of a login response.
        // None is honest there — the keyring genuinely does not know — and the next
        // successful login writes it.
        let game = entries
            .optional(KEY_GAME)
            .and_then(|s| serde_json::from_str(&s).ok());

        Ok(LoginResponse {
            gamerpic,
            gamertag,
            certificate,
            certificate_key,
            certificate_ca,
            quic_connect_string,
            server_permissions,
            minecraft_username,
            game,
        })
    }
}
