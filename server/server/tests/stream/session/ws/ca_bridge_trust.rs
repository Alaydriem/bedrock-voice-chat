//! What the WebSocket voice listener accepts while the P-256 bridge is active and after it
//! retires, through the verifier it shares with the other listeners.

use std::net::SocketAddr;
use std::sync::Arc;

use bvc_server_lib::config::ApplicationConfig;
use bvc_server_lib::services::{CertificateRevocationService, SessionAuthorizationService};
use bvc_server_lib::stream::quic::QuicServerManager;
use bvc_server_lib::stream::session::WebSocketListener;
use bvc_server_lib::stream::session::ws::ReloadableCertResolver;
use common::rustls::{Tls13ClientConfig, Tls13Provider};
use common::structs::network::VoiceProtocol;
use rustls::RootCertStore;
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::harness::{BridgePlayer, CaBridgeFixture};

// The real listener, bound over the rotation service's verifier and certificate files.
struct WsProbe {
    address: SocketAddr,
    certificates: Arc<ReloadableCertResolver>,
}

impl WsProbe {
    async fn start(fixture: &CaBridgeFixture) -> Self {
        let database = Arc::new(fixture.db.connection.clone());
        let authorization =
            SessionAuthorizationService::new_shared(CertificateRevocationService::new_shared());
        let spawner = QuicServerManager::new(
            ApplicationConfig::default(),
            authorization.clone(),
            database.clone(),
            fixture.rotation.quic_tls(),
        )
        .session_spawner();
        let (certificate, key) = fixture.rotation.server_certificate_paths();

        let (listener, address) = WebSocketListener::bind(
            &certificate,
            &key,
            fixture.rotation.mandatory_verifier(),
            spawner,
            authorization,
            database,
        )
        .await
        .expect("bind");
        let certificates = listener.certificates();
        tokio::spawn(listener.start());

        Self {
            address,
            certificates,
        }
    }

    // `true` when the player completes the TLS handshake and the WebSocket upgrade.
    async fn upgrades(&self, trust: Vec<CertificateDer<'static>>, player: &BridgePlayer) -> bool {
        let mut roots = RootCertStore::empty();
        for root in trust {
            roots.add(root).expect("root");
        }
        let verifier =
            WebPkiServerVerifier::builder_with_provider(Arc::new(roots), Tls13Provider::provider())
                .build()
                .expect("verifier");
        let mut config = Tls13ClientConfig::new(verifier, Some((player.chain(), player.key())))
            .expect("client config");
        config.alpn_protocols = vec![VoiceProtocol::ALPN.to_vec()];

        let Ok(tcp) = TcpStream::connect(self.address).await else {
            return false;
        };
        let name = ServerName::try_from("localhost").expect("name");
        let Ok(tls) = TlsConnector::from(Arc::new(config)).connect(name, tcp).await else {
            return false;
        };
        let request = "wss://localhost/".into_client_request().expect("request");

        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            tokio_tungstenite::client_async(request, tls),
        )
        .await
        .is_ok_and(|upgraded| upgraded.is_ok())
    }
}

#[tokio::test]
async fn a_p256_player_completes_the_websocket_handshake_while_bridged() {
    let fixture = CaBridgeFixture::upgraded().await;
    fixture.insert_player("Steve").await;
    let probe = WsProbe::start(&fixture).await;
    let player = fixture.legacy_player("Steve");

    let upgraded = probe.upgrades(vec![fixture.legacy_der()], &player).await;

    assert!(upgraded, "a client that trusts only the legacy authority is served through the bridge");
}

#[tokio::test]
async fn a_p256_player_is_refused_on_websocket_after_retirement() {
    let fixture = CaBridgeFixture::upgraded().await;
    fixture.insert_player("Steve").await;
    let probe = WsProbe::start(&fixture).await;
    let player = fixture.legacy_player("Steve");
    let trust = vec![fixture.legacy_der(), fixture.root_der()];
    assert!(probe.upgrades(trust.clone(), &player).await);

    fixture
        .rotation
        .tick(fixture.t0 + time::Duration::days(15))
        .await
        .expect("tick");
    probe.certificates.reload().expect("reload");
    let upgraded = probe.upgrades(trust, &player).await;

    assert!(!upgraded, "a new connection sees the retired trust");
}
