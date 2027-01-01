use std::time::Duration;

use crate::harness::client_proc::ClientProc;
#[cfg(windows)]
use crate::harness::native_keychain::NativeKeychain;
use crate::harness::pqc_ca_fixture::PqcCaFixture;
use crate::harness::server::EmbeddedServer;

// The WCM cap on one credential value, in characters.
const WINDOWS_CREDENTIAL_LIMIT: usize = 2560;

/// A client that last stored credentials on beta.27 has plain per-field keyring entries and no
/// vault. The first read returns them, moves them into the vault, and removes the plain entries.
/// A second read, with the in-memory copy dropped, comes from the vault.
///
/// The client uses the mock keychain, as every test client does except the one below, so this
/// also checks that it puts nothing in Windows Credential Manager.
#[tokio::test(flavor = "multi_thread")]
async fn keyring_vault_a_beta27_plain_keyring_is_moved_into_the_vault() {
    let fixture = PqcCaFixture::new(&["localhost", "127.0.0.1"]);
    let data_dir = tempfile::tempdir().expect("create temp data dir");

    let rocket_port = EmbeddedServer::free_port_tcp();
    let quic_port = EmbeddedServer::free_port_udp();
    let config_json = EmbeddedServer::config_json(rocket_port, quic_port, data_dir.path());
    let certs_path = data_dir.path().join("certificates");

    let lib = EmbeddedServer::load_library();
    let server =
        EmbeddedServer::start(lib, &config_json, rocket_port, quic_port, &certs_path).await;

    let code = server.login_code("Vaulted");
    let url = format!("https://127.0.0.1:{}", server.rocket_port());
    #[cfg(windows)]
    let before = NativeKeychain::entries("Vaulted");
    let client = ClientProc::spawn("Vaulted", &code, &url, "vault");
    client
        .await_connected(Duration::from_secs(20))
        .expect("client logs in and connects");

    let (legacy_cert, legacy_key) = fixture.legacy_player("minecraft:Vaulted");
    client
        .seed_legacy_keyring(
            &fixture.legacy_ca,
            &legacy_cert,
            &legacy_key,
            Duration::from_secs(20),
        )
        .expect("the plain beta.27 entries are written");
    #[cfg(windows)]
    assert_eq!(
        NativeKeychain::entries("Vaulted"),
        before,
        "a test client wrote to the native keychain"
    );

    let (certificate_ca, certificate, vault_file, legacy_entries) = client
        .read_credentials(Duration::from_secs(20))
        .expect("the first read returns the beta.27 login");
    assert_eq!(certificate_ca, fixture.legacy_ca);
    assert_eq!(certificate, legacy_cert);
    assert!(vault_file, "the first read wrote a vault file");
    assert!(!legacy_entries, "the plain entries are gone");

    let (certificate_ca, certificate, vault_file, legacy_entries) = client
        .read_credentials(Duration::from_secs(20))
        .expect("the second read comes from the vault");
    assert_eq!(certificate_ca, fixture.legacy_ca);
    assert_eq!(certificate, legacy_cert);
    assert!(vault_file);
    assert!(!legacy_entries);

    client.shutdown();
    drop(server);
}

/// A code login against a server that issues ML-DSA-87 stores on this platform, whatever its
/// keyring caps a value at, and reads back through the vault.
///
/// The only scenario that uses the native keychain. On Windows it also looks at Credential
/// Manager from outside the client: the login is there while the client runs, and gone after.
#[tokio::test(flavor = "multi_thread")]
async fn keyring_vault_an_ml_dsa_87_login_is_stored_on_this_platform() {
    let data_dir = tempfile::tempdir().expect("create temp data dir");

    let rocket_port = EmbeddedServer::free_port_tcp();
    let quic_port = EmbeddedServer::free_port_udp();
    let config_json = EmbeddedServer::config_json(rocket_port, quic_port, data_dir.path());
    let certs_path = data_dir.path().join("certificates");

    let lib = EmbeddedServer::load_library();
    let server =
        EmbeddedServer::start(lib, &config_json, rocket_port, quic_port, &certs_path).await;

    let code = server.login_code("Sealed");
    let url = format!("https://127.0.0.1:{}", server.rocket_port());
    #[cfg(windows)]
    let before = NativeKeychain::entries("Sealed");
    let client = ClientProc::spawn_with_native_keychain("Sealed", &code, &url, "vault");
    client
        .await_connected(Duration::from_secs(20))
        .expect("client logs in, stores the login and connects");

    let (certificate_ca, certificate, vault_file, legacy_entries) = client
        .read_credentials(Duration::from_secs(20))
        .expect("the stored login reads back");
    assert!(
        certificate.len() > WINDOWS_CREDENTIAL_LIMIT,
        "the certificate is past what one keyring value holds"
    );
    assert!(certificate_ca.contains("BEGIN CERTIFICATE"));
    assert!(
        certificate.starts_with("-----BEGIN CERTIFICATE-----"),
        "the stored certificate is the ML-DSA-87 PEM"
    );
    assert!(vault_file);
    assert!(!legacy_entries);
    #[cfg(windows)]
    assert_eq!(
        NativeKeychain::entries("Sealed").len(),
        before.len() + 1,
        "the native keychain holds the vault key and nothing else"
    );

    client.shutdown();
    #[cfg(windows)]
    assert_eq!(
        NativeKeychain::entries("Sealed"),
        before,
        "the client left its login in the native keychain"
    );
    drop(server);
}
