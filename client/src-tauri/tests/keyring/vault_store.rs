use bvc_client_lib::{CredentialVault, VaultKey, VaultStore};
use common::response::LoginResponse;
use tempfile::TempDir;

use super::fake_entries::FakeEntries;

const SERVER: &str = "https://store.example.invalid";

fn response(gamertag: &str) -> LoginResponse {
    LoginResponse {
        gamerpic: "https://example.invalid/pic.png".to_string(),
        gamertag: gamertag.to_string(),
        certificate: "cert-pem".to_string(),
        certificate_key: "cert-key-pem".to_string(),
        certificate_ca: "ca-pem".to_string(),
        quic_connect_string: "quic://example.invalid:443".to_string(),
        minecraft_username: Some("Alaydriem".to_string()),
        server_permissions: None,
        game: None,
    }
}

// A directory on the temporary name makes the next write fail before it replaces the vault.
fn block_writes(dir: &TempDir) {
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let mut blocked = vault.path_for(SERVER).into_os_string();
    blocked.push(".tmp");
    std::fs::create_dir(&blocked).expect("block the temporary name");
}

fn seed_plain_entries(entries: &FakeEntries) {
    entries.put("gamerpic", "https://example.invalid/pic.png");
    entries.put("gamertag", "Legacy");
    entries.put("certificate", "legacy-cert");
    entries.put("certificate_key", "legacy-key");
    entries.put("certificate_ca", "legacy-ca");
    entries.put("quic_connect_string", "quic://example.invalid:443");
    entries.put("minecraft_username", "LegacyMc");
    entries.put("game", &game_json());
}

fn game_json() -> String {
    serde_json::to_string(&common::Game::Minecraft).expect("serialise the game")
}

// The key may still be in the keyring when it cannot be read. Writing a new one over it would
// orphan the vault it opens.
#[test]
fn a_transient_key_read_error_refuses_the_store_and_keeps_the_vault() {
    let dir = TempDir::new().expect("temp dir");
    let entries = FakeEntries::new();
    let store = VaultStore::new(
        entries.clone(),
        CredentialVault::new(dir.path().to_path_buf()),
    );
    store.seal(SERVER, &response("Previous")).expect("first login");
    let stored_key = entries.value("vault_key").expect("a key was created");
    let writes_before = entries.writes();

    entries.fail_reads_of("vault_key");
    let refused = store.seal(SERVER, &response("Replacement"));

    assert!(refused.is_err(), "the store is refused");
    assert_eq!(entries.value("vault_key"), Some(stored_key.clone()));
    assert_eq!(entries.writes(), writes_before, "the keyring was not written");

    entries.restore_reads_of("vault_key");
    let kept = store.load::<LoginResponse>(SERVER).expect("the previous login still opens");
    assert_eq!(kept.record.gamertag, "Previous");
    VaultKey::from_base64(&stored_key).expect("the key is intact");
}

#[test]
fn a_failed_seal_deletes_only_a_key_this_store_created() {
    // A first login: the key this call created goes again with the failed seal.
    let dir = TempDir::new().expect("temp dir");
    let entries = FakeEntries::new();
    let store = VaultStore::new(
        entries.clone(),
        CredentialVault::new(dir.path().to_path_buf()),
    );
    block_writes(&dir);

    assert!(store.seal(SERVER, &response("First")).is_err());
    assert_eq!(entries.value("vault_key"), None, "no key is left behind");

    // A later login with a key already stored: the failed seal leaves that key alone.
    let dir = TempDir::new().expect("temp dir");
    let entries = FakeEntries::new();
    let store = VaultStore::new(
        entries.clone(),
        CredentialVault::new(dir.path().to_path_buf()),
    );
    store.seal(SERVER, &response("Previous")).expect("first login");
    let stored_key = entries.value("vault_key").expect("a key was created");
    block_writes(&dir);

    assert!(store.seal(SERVER, &response("Replacement")).is_err());

    assert_eq!(entries.value("vault_key"), Some(stored_key));
    assert_eq!(
        store.load::<LoginResponse>(SERVER).expect("the vault opens").record.gamertag,
        "Previous"
    );
}

// An entry that cannot be read may still hold the only copy of a field. Moving the keyring then
// would delete it.
#[test]
fn a_failed_optional_read_keeps_the_plain_entries() {
    let dir = TempDir::new().expect("temp dir");
    let entries = FakeEntries::new();
    seed_plain_entries(&entries);
    let store = VaultStore::new(
        entries.clone(),
        CredentialVault::new(dir.path().to_path_buf()),
    );

    entries.fail_reads_of("game");
    let partial = store.load::<LoginResponse>(SERVER).expect("the required entries read");

    assert!(!partial.complete, "the login is marked partial");
    assert_eq!(partial.record.gamertag, "Legacy");
    assert!(!store.has_vault(SERVER), "nothing was sealed");
    assert_eq!(entries.value("game"), Some(game_json()));
    assert_eq!(entries.value("minecraft_username"), Some("LegacyMc".to_string()));
    assert_eq!(entries.value("vault_key"), None);

    // The next read works: the whole keyring moves.
    entries.restore_reads_of("game");
    let moved = store.load::<LoginResponse>(SERVER).expect("the move happens");

    assert!(moved.complete);
    assert_eq!(moved.record.minecraft_username.as_deref(), Some("LegacyMc"));
    assert!(moved.record.game.is_some(), "the game came across");
    assert!(store.has_vault(SERVER));
    assert!(!store.has_prior::<LoginResponse>(SERVER), "the plain entries are gone");
}
