use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::rustls::{MtlsProvider, Tls13Provider, Tls13ServerConfig};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::{CertifiedKey, SingleCertAndKey};

use crate::harness::compat_probe::CompatProbe;
use crate::harness::pqc_ca_fixture::PqcCaFixture;

const SANS: [&str; 2] = ["localhost", "127.0.0.1"];

/// A loopback HTTPS server that answers every request with `200 OK` and records the
/// certificate the client presented.
struct HttpsServer {
    addr: SocketAddr,
    peer: Arc<Mutex<Option<Vec<u8>>>>,
}

impl HttpsServer {
    fn start(fixture: &PqcCaFixture) -> Self {
        let certified = CertifiedKey::from_der(
            fixture.bare_chain(),
            PqcCaFixture::key_der(&fixture.server_key),
            &Tls13Provider::provider(),
        )
        .expect("the server key loads");
        let config = Arc::new(
            Tls13ServerConfig::new(
                Arc::new(SingleCertAndKey::from(certified)),
                Some(fixture.client_roots()),
                false,
            )
            .expect("server config"),
        );

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("local addr");
        let peer: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));

        let accept_peer = peer.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let config = config.clone();
                let peer = accept_peer.clone();
                std::thread::spawn(move || Self::serve(stream, config, peer));
            }
        });

        Self { addr, peer }
    }

    fn serve(
        stream: std::net::TcpStream,
        config: Arc<rustls::ServerConfig>,
        peer: Arc<Mutex<Option<Vec<u8>>>>,
    ) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let Ok(connection) = rustls::ServerConnection::new(config) else {
            return;
        };
        let mut tls = rustls::StreamOwned::new(connection, stream);

        let mut request = Vec::new();
        let mut buf = [0u8; 4096];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            match tls.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => request.extend_from_slice(&buf[..n]),
            }
        }

        if let Some(certs) = tls.conn.peer_certificates() {
            if let Some(first) = certs.first() {
                *peer.lock().unwrap() = Some(first.as_ref().to_vec());
            }
        }

        let _ = tls.write_all(
            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok",
        );
        let _ = tls.flush();
        tls.conn.send_close_notify();
        let _ = tls.flush();
    }

    fn url(&self) -> String {
        format!("https://127.0.0.1:{}/", self.addr.port())
    }

    fn peer_certificate_der(&self) -> Option<Vec<u8>> {
        self.peer.lock().unwrap().clone()
    }
}

/// A loopback QUIC server that requires a client certificate.
struct QuicServer {
    addr: SocketAddr,
    accepted: Arc<AtomicBool>,
}

impl QuicServer {
    fn start(
        client_roots: Vec<CertificateDer<'static>>,
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> Self {
        let provider = MtlsProvider::new_from_der(client_roots, chain, key);
        let mut server = common::s2n_quic::Server::builder()
            .with_tls(provider)
            .expect("server tls")
            .with_io("127.0.0.1:0")
            .expect("server io")
            .start()
            .expect("server start");
        let addr = server.local_addr().expect("server address");
        let accepted = Arc::new(AtomicBool::new(false));

        let flag = accepted.clone();
        tokio::spawn(async move {
            while let Some(connection) = server.accept().await {
                flag.store(true, Ordering::SeqCst);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    drop(connection);
                });
            }
        });

        Self { addr, accepted }
    }

    async fn accepted_one_connection(&self) -> bool {
        for _ in 0..30 {
            if self.accepted.load(Ordering::SeqCst) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        false
    }
}

struct Files {
    dir: tempfile::TempDir,
}

impl Files {
    fn new(fixture: &PqcCaFixture) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        fixture.write(dir.path());
        Self { dir }
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).to_string_lossy().to_string()
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the beta.27 probe: mise run test-compat-beta27"]
async fn compat_beta27_signs_with_an_ml_dsa_87_client_key_over_https() {
    let fixture = PqcCaFixture::new(&SANS);
    let files = Files::new(&fixture);
    let identity = files.path("identity.pem");
    std::fs::write(
        &identity,
        PqcCaFixture::identity_pem(&fixture.player_mldsa_cert, &fixture.player_mldsa_key),
    )
    .expect("write identity");
    let server = HttpsServer::start(&fixture);

    let result = CompatProbe::run(&["api", &server.url(), &files.path("root.pem"), &identity]).await;

    assert_eq!(
        result.exit_code, 0,
        "beta.27 must not panic loading an ML-DSA-87 identity: {}",
        result.detail
    );
    assert!(result.detail.contains("200"), "detail: {}", result.detail);
    assert_eq!(
        server.peer_certificate_der().as_deref(),
        Some(fixture.player_mldsa_cert_der().as_ref())
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the beta.27 probe: mise run test-compat-beta27"]
async fn compat_beta27_verifies_the_quic_chain_through_the_bridge() {
    let fixture = PqcCaFixture::new(&SANS);
    let files = Files::new(&fixture);
    let server = QuicServer::start(
        fixture.client_roots(),
        fixture.bridged_chain(),
        PqcCaFixture::key_der(&fixture.server_key),
    );

    let result = CompatProbe::run(&[
        "quic",
        &server.addr.to_string(),
        "localhost",
        &files.path("legacy_ca.pem"),
        &files.path("player_mldsa_cert.pem"),
        &files.path("player_mldsa_key.pem"),
    ])
    .await;

    assert_eq!(result.exit_code, 0, "detail: {}", result.detail);
    assert!(server.accepted_one_connection().await);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the beta.27 probe: mise run test-compat-beta27"]
async fn compat_beta27_refuses_the_quic_chain_without_the_bridge() {
    let fixture = PqcCaFixture::new(&SANS);
    let files = Files::new(&fixture);
    let server = QuicServer::start(
        fixture.client_roots(),
        fixture.bare_chain(),
        PqcCaFixture::key_der(&fixture.server_key),
    );

    let result = CompatProbe::run(&[
        "quic",
        &server.addr.to_string(),
        "localhost",
        &files.path("legacy_ca.pem"),
        &files.path("player_mldsa_cert.pem"),
        &files.path("player_mldsa_key.pem"),
    ])
    .await;

    assert_eq!(result.exit_code, 1, "detail: {}", result.detail);
    assert!(
        result.detail.contains("UnknownIssuer")
            || result.detail.contains("BadCertificate")
            || result.detail.contains("invalid certificate"),
        "detail: {}",
        result.detail
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the beta.27 probe: mise run test-compat-beta27"]
async fn compat_beta27_p256_certificate_is_accepted_while_bridged() {
    let fixture = PqcCaFixture::new(&SANS);
    let files = Files::new(&fixture);
    let server = QuicServer::start(
        fixture.client_roots(),
        fixture.bridged_chain(),
        PqcCaFixture::key_der(&fixture.server_key),
    );

    let result = CompatProbe::run(&[
        "quic",
        &server.addr.to_string(),
        "localhost",
        &files.path("legacy_ca.pem"),
        &files.path("player_p256_cert.pem"),
        &files.path("player_p256_key.pem"),
    ])
    .await;

    assert_eq!(result.exit_code, 0, "detail: {}", result.detail);
    assert!(server.accepted_one_connection().await);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the beta.27 probe: mise run test-compat-beta27"]
async fn compat_beta27_ignores_certificate_ca_in_the_state_response() {
    let fixture = PqcCaFixture::new(&SANS);
    let files = Files::new(&fixture);
    let body = serde_json::json!({
        "server_permissions": { "allowed": [] },
        "certificate": fixture.player_mldsa_cert,
        "certificate_key": fixture.player_mldsa_key,
        "certificate_ca": fixture.root,
    });
    let response = files.path("state.json");
    std::fs::write(&response, body.to_string()).expect("write state response");

    let result = CompatProbe::run(&["state", &response]).await;

    assert_eq!(result.exit_code, 0, "detail: {}", result.detail);
    assert!(
        result.detail.contains("certificate=Some"),
        "detail: {}",
        result.detail
    );
}
