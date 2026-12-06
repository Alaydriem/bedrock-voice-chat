use bvc_client_lib::{CredentialVault, KeyringService, VaultKey};
use common::response::LoginResponse;
use tempfile::TempDir;

const SERVER: &str = "https://rollback.example.invalid";

fn response(gamertag: &str) -> LoginResponse {
    LoginResponse {
        gamerpic: "https://example.invalid/pic.png".to_string(),
        gamertag: gamertag.to_string(),
        certificate: "cert-pem".to_string(),
        certificate_key: "cert-key-pem".to_string(),
        certificate_ca: "ca-pem".to_string(),
        quic_connect_string: "quic://example.invalid:443".to_string(),
        minecraft_username: None,
        server_permissions: None,
        game: None,
    }
}

// A store that fails leaves the previous identity readable and the directory with no half-written
// file: the write goes to a temporary name and replaces the vault only once it is complete.
#[test]
fn a_failed_store_leaves_the_previous_identity_readable() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");
    vault
        .seal(SERVER, &key, &response("Previous"))
        .expect("the first login is stored");

    let mut blocked = vault.path_for(SERVER).into_os_string();
    blocked.push(".tmp");
    std::fs::create_dir(&blocked).expect("block the temporary name");

    assert!(vault.seal(SERVER, &key, &response("Replacement")).is_err());

    let kept = vault
        .open::<LoginResponse>(SERVER, &key)
        .expect("the previous identity opens")
        .expect("the previous identity exists");
    assert_eq!(kept.gamertag, "Previous");
}

// A failed first login has no previous identity: nothing is left that reads back as one.
#[test]
fn a_failed_first_store_leaves_no_vault() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");

    let mut blocked = vault.path_for(SERVER).into_os_string();
    blocked.push(".tmp");
    std::fs::create_dir(&blocked).expect("block the temporary name");

    assert!(vault.seal(SERVER, &key, &response("First")).is_err());

    assert!(!vault.exists(SERVER));
    assert!(vault.open::<LoginResponse>(SERVER, &key).expect("open").is_none());
}

// A beta.27 keyring still holds both retired keys. Logout must remove them, and a login of this
// build never writes them.
#[test]
fn logout_deletes_the_retired_keys() {
    for retired in KeyringService::RETIRED_KEYS {
        assert!(
            KeyringService::DELETED_KEYS.contains(&retired),
            "{retired} must be deleted at logout"
        );
    }
}
