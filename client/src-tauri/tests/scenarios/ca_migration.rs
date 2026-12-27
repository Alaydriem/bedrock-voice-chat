use std::time::Duration;

use common::crypto::X509SignatureVerifier;
use x509_parser::prelude::*;

use crate::harness::ca_rows::CaRows;
use crate::harness::client_proc::ClientProc;
use crate::harness::pqc_ca_fixture::PqcCaFixture;
use crate::harness::server::EmbeddedServer;

const GAMERTAG: &str = "Migrator";

/// Reads certificate PEM text the way the scenario needs it.
struct CertificatePem;

impl CertificatePem {
    fn is_ml_dsa_87(pem: &str) -> bool {
        let Some(first) = rustls_pemfile::certs(&mut pem.as_bytes()).next() else {
            return false;
        };
        let Ok(der) = first else {
            return false;
        };
        let Ok((_, cert)) = X509Certificate::from_der(der.as_ref()) else {
            return false;
        };
        X509SignatureVerifier::is_ml_dsa_87(&cert.signature_algorithm.algorithm)
            && X509SignatureVerifier::is_ml_dsa_87(&cert.public_key().algorithm.algorithm)
    }
}

/// A client that last logged in on beta.27 holds the P-256 authority and a P-256 identity.
/// Against a server that still bridges it connects, takes the ML-DSA-87 root and certificate
/// on one state call, keeps connecting after the server retires the bridge, and has its old
/// credentials refused once the bridge is gone.
#[tokio::test(flavor = "multi_thread")]
async fn ca_migration_beta28_client_moves_to_the_root_and_connects_without_the_bridge() {
    let fixture = PqcCaFixture::new(&["localhost", "127.0.0.1"]);

    let data_dir = tempfile::tempdir().expect("create temp data dir");
    let certs_path = data_dir.path().join("certificates");
    std::fs::create_dir_all(&certs_path).expect("create certificates dir");
    std::fs::write(certs_path.join("ca.crt"), &fixture.legacy_ca).expect("write legacy ca.crt");
    std::fs::write(certs_path.join("ca.key"), &fixture.legacy_key).expect("write legacy ca.key");

    let rocket_port = EmbeddedServer::free_port_tcp();
    let quic_port = EmbeddedServer::free_port_udp();
    let config_json = EmbeddedServer::config_json(rocket_port, quic_port, data_dir.path());

    let lib = EmbeddedServer::load_library();
    let server =
        EmbeddedServer::start(lib, &config_json, rocket_port, quic_port, &certs_path).await;

    let code = server.login_code(GAMERTAG);
    let url = format!("https://127.0.0.1:{}", server.rocket_port());
    let client = ClientProc::spawn(GAMERTAG, &code, &url, "migration");
    client
        .await_connected(Duration::from_secs(20))
        .expect("client logs in and connects");

    let (legacy_cert, legacy_key) = fixture.legacy_player(&format!("minecraft:{GAMERTAG}"));
    client
        .seed_credentials(
            &fixture.legacy_ca,
            &legacy_cert,
            &legacy_key,
            None,
            Duration::from_secs(20),
        )
        .expect("the legacy credentials are stored");

    client
        .reconnect(Duration::from_secs(30))
        .expect("the legacy credentials connect through the bridge");

    let (certificate_ca, certificate) = client
        .refresh_server_state(Duration::from_secs(30))
        .expect("the state call succeeds");
    assert_eq!(
        certificate_ca,
        server.ca_pem(),
        "the keyring holds the server's root after one state call"
    );
    assert!(
        CertificatePem::is_ml_dsa_87(&certificate),
        "the keyring holds an ML-DSA-87 certificate after one state call"
    );

    client
        .disconnect(Duration::from_secs(20))
        .expect("the voice stream stops");
    let database = server.database_path();
    CaRows::backdate_root(&database, 16);
    let server = server.restart().await;

    let (retired_at, key_pem) = CaRows::legacy(&database);
    assert!(retired_at.is_some(), "the legacy authority is retired");
    assert!(key_pem.is_none(), "the legacy private key is erased");

    client
        .reconnect(Duration::from_secs(30))
        .expect("the refreshed credentials connect with no bridge");

    // The old root cannot verify the config fetch, so the client dials the stored port. It
    // has to be the restarted listener's for the refusal below to come from that listener.
    client
        .seed_credentials(
            &fixture.legacy_ca,
            &legacy_cert,
            &legacy_key,
            Some(server.quic_port()),
            Duration::from_secs(20),
        )
        .expect("the legacy credentials are stored again");
    let refused = client.reconnect(Duration::from_secs(60));
    let refusal =
        refused.expect_err("the P-256 credentials are refused once the bridge is retired");
    assert!(
        refusal.starts_with("QUIC_FAIL: Certificate"),
        "the listener answers and the handshake fails on the certificate: {refusal}"
    );

    client.shutdown();
    drop(server);
}
