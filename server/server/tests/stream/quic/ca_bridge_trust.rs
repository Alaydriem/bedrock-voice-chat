//! What a QUIC handshake accepts while the P-256 bridge is active and after it retires, against
//! the provider the server runs with.

use std::net::SocketAddr;
use std::time::Duration;

use bvc_server_lib::services::CaRotationService;
use common::rustls::MtlsProvider;
use common::s2n_quic::client::Connect;
use common::s2n_quic::{Client, Server};
use rustls::pki_types::CertificateDer;
use tokio::sync::mpsc;

use crate::harness::{BridgePlayer, CaBridgeFixture};

// A real s2n-quic server over the rotation service's provider. It reports each connection that
// completes its handshake, which includes the check of the client certificate.
struct QuicProbe {
    address: SocketAddr,
    accepted: mpsc::UnboundedReceiver<()>,
}

impl QuicProbe {
    fn start(rotation: &CaRotationService) -> Self {
        let mut server = Server::builder()
            .with_tls(rotation.quic_tls())
            .expect("tls")
            .with_io("127.0.0.1:0")
            .expect("io")
            .start()
            .expect("server");
        let address = server.local_addr().expect("address");
        let (sender, accepted) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Some(connection) = server.accept().await {
                let _ = sender.send(());
                held.push(connection);
            }
        });

        Self { address, accepted }
    }

    // A new connection from a client that trusts `trust` and presents `player`. `true` when the
    // server completed the handshake.
    async fn connects(&mut self, trust: Vec<CertificateDer<'static>>, player: &BridgePlayer) -> bool {
        while self.accepted.try_recv().is_ok() {}

        let provider = MtlsProvider::new_from_der(trust, player.chain(), player.key());
        let client = Client::builder()
            .with_tls(provider)
            .expect("tls")
            .with_io("127.0.0.1:0")
            .expect("io")
            .start()
            .expect("client");
        let connect = Connect::new(self.address).with_server_name("localhost");
        let _connection =
            tokio::time::timeout(Duration::from_secs(5), client.connect(connect)).await;

        tokio::time::timeout(Duration::from_secs(3), self.accepted.recv())
            .await
            .is_ok_and(|accepted| accepted.is_some())
    }
}

#[tokio::test]
async fn a_p256_player_connects_over_quic_while_bridged() {
    let fixture = CaBridgeFixture::upgraded().await;
    let mut probe = QuicProbe::start(&fixture.rotation);
    let player = fixture.legacy_player("Steve");

    let connected = probe.connects(vec![fixture.legacy_der()], &player).await;

    assert!(connected, "a client that trusts only the legacy authority is served through the bridge");
}

#[tokio::test]
async fn a_p256_player_is_refused_over_quic_after_retirement() {
    let fixture = CaBridgeFixture::upgraded().await;
    let mut probe = QuicProbe::start(&fixture.rotation);
    let player = fixture.legacy_player("Steve");
    let trust = vec![fixture.legacy_der(), fixture.root_der()];
    assert!(probe.connects(trust.clone(), &player).await);

    fixture
        .rotation
        .tick(fixture.t0 + time::Duration::days(15))
        .await
        .expect("tick");
    let connected = probe.connects(trust, &player).await;

    assert!(!connected, "a new connection sees the retired trust");
}

#[tokio::test]
async fn an_ml_dsa_player_trusting_the_root_connects_after_retirement() {
    let fixture = CaBridgeFixture::upgraded().await;
    let mut probe = QuicProbe::start(&fixture.rotation);
    let player = fixture.root_player("Alex");

    fixture
        .rotation
        .tick(fixture.t0 + time::Duration::days(15))
        .await
        .expect("tick");
    let connected = probe.connects(vec![fixture.root_der()], &player).await;

    assert!(connected);
}
