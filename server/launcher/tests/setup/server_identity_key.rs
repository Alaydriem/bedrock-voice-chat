use std::fs;
use std::time::Duration;

use bvc_launcher::setup::ServerIdentityKey;

fn key(dir: &tempfile::TempDir, attempts: u32) -> ServerIdentityKey {
    ServerIdentityKey::new(
        dir.path().join("keys").join("server_identity_key.pem"),
        attempts,
        Duration::ZERO,
    )
}

#[test]
fn an_existing_key_sends_nothing() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("keys")).unwrap();
    fs::write(dir.path().join("keys").join("server_identity_key.pem"), "pem").unwrap();
    let mut sent = 0;

    assert!(key(&dir, 3).ensure(|_| sent += 1));
    assert_eq!(sent, 0);
}

// BDS ignores its console until it has started, so the first commands may be lost.
#[test]
fn the_save_command_is_sent_again_until_bds_writes_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keys").join("server_identity_key.pem");
    let mut sent = Vec::new();

    let saved = key(&dir, 5).ensure(|command| {
        sent.push(command.to_vec());
        if sent.len() == 2 {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "pem").unwrap();
        }
    });

    assert!(saved);
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|c| c == b"serveridentity save\n"));
}

#[test]
fn a_bds_that_never_saves_stops_after_the_attempts() {
    let dir = tempfile::tempdir().unwrap();
    let mut sent = 0;

    assert!(!key(&dir, 3).ensure(|_| sent += 1));
    assert_eq!(sent, 3);
}
