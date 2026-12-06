//! The TLS 1.2 listener the Bedrock Dedicated Server mod reaches through the demultiplexer.
//!
//! It carries the nine routes the mod calls with its access token and nothing else, accepts
//! TLS 1.2 with AES-256-GCM, and asks for no client certificate.

use std::collections::BTreeSet;

use bvc_server_lib::http::manager::{BdsRoutes, LoopbackRoutes};
use rustls::pki_types::pem::PemObject;
use rustls::{CipherSuite, NamedGroup, ProtocolVersion};

use crate::harness::{BdsServer, Negotiated, TlsProbe};

const EMPTY_POSITIONS: &str = r#"{"game":"minecraft","players":[]}"#;

#[test]
fn exactly_the_bds_routes_are_mounted() {
    let mounted: BTreeSet<(String, String)> = BdsRoutes::routes()
        .into_iter()
        .flat_map(|(prefix, routes)| {
            routes
                .into_iter()
                .map(|route| {
                    (
                        route.method.expect("a route with a method").to_string(),
                        LoopbackRoutes::full_path(prefix, &route),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let expected: BTreeSet<(String, String)> = BdsRoutes::ROUTES
        .iter()
        .map(|(method, path)| (method.to_string(), path.to_string()))
        .collect();

    assert_eq!(mounted, expected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tls12_client_reaches_the_position_route() {
    let server = BdsServer::start().await.unwrap();

    let response = server
        .tls12_client()
        .unwrap()
        .post(format!("{}/api/position", server.base_url()))
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", server.token))
        .body(EMPTY_POSITIONS)
        .send()
        .await
        .unwrap();

    assert!(response.status().is_success(), "status {}", response.status());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tls12_client_gets_404_on_a_player_route() {
    let server = BdsServer::start().await.unwrap();
    let client = server.tls12_client().unwrap();

    for path in ["/api/auth/introspect", "/metrics"] {
        let response = client
            .get(format!("{}{path}", server.base_url()))
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 404, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tls12_client_reaches_the_state_route() {
    let server = BdsServer::start().await.unwrap();

    let response = server
        .tls12_client()
        .unwrap()
        .get(format!("{}/api/state?id=Steve", server.base_url()))
        .header("Authorization", format!("Bearer {}", server.token))
        .send()
        .await
        .unwrap();

    assert!(response.status().is_success(), "status {}", response.status());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tls12_handshake_uses_ecdhe_aes_256_gcm() {
    let server = BdsServer::start().await.unwrap();

    let outcome = TlsProbe::handshake(server.addr(), "localhost", TlsProbe::tls12_only())
        .await
        .expect("a TLS 1.2 handshake");

    assert_eq!(outcome.version, ProtocolVersion::TLSv1_2);
    assert_eq!(
        outcome.suite,
        CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tls12_chacha20_only_client_is_refused() {
    let server = BdsServer::start().await.unwrap();

    let outcome = TlsProbe::handshake(
        server.addr(),
        "localhost",
        TlsProbe::tls12_chacha20_only(),
    )
    .await;

    // The server shares no suite with the client, so it ends the handshake.
    assert_eq!(
        outcome,
        Err(rustls::Error::AlertReceived(
            rustls::AlertDescription::HandshakeFailure
        ))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tls13_client_on_the_bds_listener_negotiates_x25519mlkem768() {
    let server = BdsServer::start().await.unwrap();

    let outcome = TlsProbe::handshake(server.addr(), "localhost", TlsProbe::tls13()).await;

    assert_eq!(
        outcome,
        Ok(Negotiated {
            version: ProtocolVersion::TLSv1_3,
            suite: CipherSuite::TLS13_AES_256_GCM_SHA384,
            group: NamedGroup::X25519MLKEM768,
        })
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_bds_listener_asks_for_no_client_certificate() {
    let server = BdsServer::start().await.unwrap();
    let identity = server.client_identity().unwrap();
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .https_only(true)
        .add_root_certificate(reqwest::Certificate::from_pem(server.ca_pem.as_bytes()).unwrap())
        .identity(reqwest::Identity::from_pem(identity.as_bytes()).unwrap())
        .max_tls_version(reqwest::tls::Version::TLS_1_2)
        .build()
        .unwrap();

    let response = client
        .get(format!("{}/api/auth/introspect", server.base_url()))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restarted_bds_listener_presents_the_renewed_certificate() {
    let mut server = BdsServer::start().await.unwrap();
    let before = TlsProbe::peer_certificate(server.addr(), "localhost", TlsProbe::tls12_only())
        .await
        .unwrap();

    server.renew_certificate().unwrap();
    server.stop().await.unwrap();
    server.launch().await.unwrap();

    let after = TlsProbe::peer_certificate(server.addr(), "localhost", TlsProbe::tls12_only())
        .await
        .unwrap();
    let on_disk = rustls::pki_types::CertificateDer::pem_file_iter(&server.certificate_path)
        .unwrap()
        .next()
        .unwrap()
        .unwrap();

    assert_ne!(before, after);
    assert_eq!(after, on_disk.as_ref());
}
