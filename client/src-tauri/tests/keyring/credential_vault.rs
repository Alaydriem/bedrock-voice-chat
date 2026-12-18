use bvc_client_lib::{CredentialVault, VaultKey};
use common::crypto::MlDsaSigningKey;
use common::response::LoginResponse;
use rcgen::{CertificateParams, KeyPair, PKCS_ML_DSA_87};
use tempfile::TempDir;

const SERVER: &str = "https://vault.example.invalid:8443";

/// A real ML-DSA-87 certificate and key, the size a beta.28 login carries.
struct MlDsaPem;

impl MlDsaPem {
    fn certificate_and_key() -> (String, String) {
        let pair = KeyPair::generate_for(&PKCS_ML_DSA_87).expect("ML-DSA-87 key");
        let key_pem = pair.serialize_pem();
        let signer = MlDsaSigningKey::from_pkcs8_pem(&key_pem).expect("signing key");
        let params = CertificateParams::new(vec!["localhost".to_string()]).expect("params");
        let certificate = params.self_signed(&signer).expect("certificate").pem();
        (certificate, key_pem)
    }
}

fn response() -> LoginResponse {
    let (certificate, certificate_key) = MlDsaPem::certificate_and_key();
    LoginResponse {
        gamerpic: "https://example.invalid/pic.png".to_string(),
        gamertag: "Alaydriem".to_string(),
        certificate_ca: certificate.clone(),
        certificate,
        certificate_key,
        quic_connect_string: "quic://example.invalid:443".to_string(),
        minecraft_username: Some("Alaydriem".to_string()),
        server_permissions: None,
        game: None,
    }
}

fn json(response: &LoginResponse) -> String {
    serde_json::to_string(response).expect("serialise")
}

#[test]
fn an_ml_dsa_87_login_is_sealed_and_opened() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");
    let stored = response();
    assert!(
        stored.certificate.len() > 5_000,
        "the certificate is an ML-DSA-87 size, past the Windows Credential Manager cap"
    );

    vault.seal(SERVER, &key, &stored).expect("seal");
    let opened = vault
        .open::<LoginResponse>(SERVER, &key)
        .expect("open")
        .expect("the vault exists");

    assert_eq!(json(&opened), json(&stored));

    let on_disk = std::fs::read(vault.path_for(SERVER)).expect("read the vault");
    let needle = b"BEGIN CERTIFICATE";
    assert!(
        !on_disk.windows(needle.len()).any(|window| window == needle),
        "the file holds no PEM text"
    );
}

#[test]
fn a_vault_opened_with_another_key_is_refused() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    vault
        .seal(SERVER, &VaultKey::generate().expect("key"), &response())
        .expect("seal");

    let refused = vault.open::<LoginResponse>(SERVER, &VaultKey::generate().expect("other key"));

    assert!(refused.is_err());
}

#[test]
fn a_vault_moved_to_another_server_is_refused() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");
    vault.seal(SERVER, &key, &response()).expect("seal");

    let other = "https://other.example.invalid:8443";
    std::fs::copy(vault.path_for(SERVER), vault.path_for(other)).expect("copy the vault");

    assert!(vault.open::<LoginResponse>(other, &key).is_err());
}

#[test]
fn a_flipped_byte_is_refused() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");
    vault.seal(SERVER, &key, &response()).expect("seal");

    let path = vault.path_for(SERVER);
    let original = std::fs::read(&path).expect("read the vault");
    // The version byte, the nonce, the ciphertext and the tag each refuse a change.
    for index in [0, 5, original.len() / 2, original.len() - 1] {
        let mut changed = original.clone();
        changed[index] ^= 0x01;
        std::fs::write(&path, &changed).expect("write the changed vault");

        assert!(
            vault.open::<LoginResponse>(SERVER, &key).is_err(),
            "a changed byte at {index} is refused"
        );
    }
}

#[test]
fn a_missing_vault_is_none() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());

    let opened = vault
        .open::<LoginResponse>(SERVER, &VaultKey::generate().expect("key"))
        .expect("a missing vault is not an error");

    assert!(opened.is_none());
}

#[test]
fn a_failed_seal_keeps_the_previous_vault() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");
    let first = response();
    vault.seal(SERVER, &key, &first).expect("seal");

    // A directory on the temporary name makes the write fail before the rename.
    let mut squatter = vault.path_for(SERVER).into_os_string();
    squatter.push(".tmp");
    std::fs::create_dir(&squatter).expect("squat on the temporary name");

    let mut second = response();
    second.gamertag = "Replacement".to_string();
    assert!(vault.seal(SERVER, &key, &second).is_err());

    let kept = vault
        .open::<LoginResponse>(SERVER, &key)
        .expect("the previous vault still opens")
        .expect("the previous vault exists");
    assert_eq!(json(&kept), json(&first));
}

// A crash during an in-place write leaves a short file. The next sign-in must seal over it.
#[test]
fn a_seal_replaces_a_truncated_vault() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");
    std::fs::write(vault.path_for(SERVER), [1u8, 2, 3]).expect("write a truncated vault");
    assert!(vault.open::<LoginResponse>(SERVER, &key).is_err());

    let stored = response();
    vault.seal(SERVER, &key, &stored).expect("seal");

    let opened = vault
        .open::<LoginResponse>(SERVER, &key)
        .expect("open")
        .expect("the vault exists");
    assert_eq!(json(&opened), json(&stored));
}

#[test]
fn remove_deletes_the_vault() {
    let dir = TempDir::new().expect("temp dir");
    let vault = CredentialVault::new(dir.path().to_path_buf());
    let key = VaultKey::generate().expect("key");
    vault.seal(SERVER, &key, &response()).expect("seal");
    assert!(vault.exists(SERVER));

    vault.remove(SERVER).expect("remove");

    assert!(!vault.exists(SERVER));
    assert!(vault.open::<LoginResponse>(SERVER, &key).expect("open").is_none());
    vault.remove(SERVER).expect("removing a missing vault is not an error");
}

#[test]
fn the_vault_key_refuses_a_wrong_length() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    for length in [0, 16, 31, 33, 64] {
        let encoded = STANDARD.encode(vec![7u8; length]);
        assert!(
            VaultKey::from_base64(&encoded).is_err(),
            "{length} bytes is refused"
        );
    }
    assert!(VaultKey::from_base64("not base64 !!").is_err());

    let key = VaultKey::generate().expect("key");
    assert!(VaultKey::from_base64(&key.to_base64()).is_ok());
    assert!(!format!("{key:?}").contains(&key.to_base64()));
}
