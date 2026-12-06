//! Loopback QUIC handshake time for the legacy P-256 setup, the bridged setup and the retired
//! setup. A measurement, not a check.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bvc_server_lib::runtime::ca_store::LegacyCa;
use common::rustls::{
    MtlsProvider, QuicServerTlsProvider, SwappableCertResolver, SwappableClientVerifier,
};
use common::s2n_quic::client::Connect;
use common::s2n_quic::{Client, Server};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

use crate::harness::{BridgePlayer, CaBridgeFixture, LegacyAuthority};

const HANDSHAKES: usize = 200;

// One setup under measurement: what the server presents, what the client trusts and shows.
struct Setup {
    label: &'static str,
    tls: QuicServerTlsProvider,
    chain: Vec<CertificateDer<'static>>,
    trust: Vec<CertificateDer<'static>>,
    player: BridgePlayer,
}

impl Setup {
    // A P-256 player certificate issued by the authority behind `legacy_pem`.
    fn legacy_player(legacy_pem: &str, legacy_key_pem: &str) -> BridgePlayer {
        let legacy = LegacyCa::new(legacy_pem.to_string(), legacy_key_pem.to_string())
            .expect("the legacy authority");
        let mut params =
            rcgen::CertificateParams::new(vec!["localhost".to_string()]).expect("params");
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "minecraft:Steve");
        params.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
        ];
        let key = rcgen::KeyPair::generate().expect("key");
        let certificate = params
            .signed_by(&key, &legacy.issuer().expect("issuer"))
            .expect("certificate");
        BridgePlayer::new("Steve", certificate.pem(), key.serialize_pem())
    }

    // Today's setup: the P-256 authority certificate is the QUIC leaf.
    fn before() -> Self {
        let sans = CaBridgeFixture::sans();
        let (legacy_pem, legacy_key_pem) = LegacyAuthority::generate(&sans);
        let der = CertificateDer::from_pem_slice(legacy_pem.as_bytes()).expect("certificate");
        let key = PrivateKeyDer::from_pem_slice(legacy_key_pem.as_bytes()).expect("key");
        let chain = vec![der.clone()];
        Self {
            label: "before",
            tls: QuicServerTlsProvider::new(
                SwappableCertResolver::new_shared(chain.clone(), key).expect("resolver"),
                SwappableClientVerifier::new_shared(vec![der.clone()], false).expect("verifier"),
            ),
            chain,
            trust: vec![der],
            player: Self::legacy_player(&legacy_pem, &legacy_key_pem),
        }
    }

    // The ML-DSA server certificate and the bridge, with a P-256 player.
    async fn bridged(fixture: &CaBridgeFixture) -> Self {
        Self {
            label: "bridged",
            tls: fixture.rotation.quic_tls(),
            chain: fixture.rotation.material().quic_chain(),
            trust: vec![fixture.legacy_der()],
            player: fixture.legacy_player("Steve"),
        }
    }

    // The ML-DSA server certificate alone, with an ML-DSA player.
    async fn retired(fixture: &CaBridgeFixture) -> Self {
        fixture
            .rotation
            .tick(fixture.t0 + time::Duration::days(15))
            .await
            .expect("tick");
        Self {
            label: "retired",
            tls: fixture.rotation.quic_tls(),
            chain: fixture.rotation.material().quic_chain(),
            trust: vec![fixture.root_der()],
            player: fixture.root_player("Alex"),
        }
    }

    fn chain_bytes(&self) -> usize {
        self.chain.iter().map(|c| c.as_ref().len()).sum()
    }

    // Handshake times in milliseconds, sorted.
    async fn measure(&self) -> Vec<f64> {
        let mut server = Server::builder()
            .with_tls(self.tls.clone())
            .expect("tls")
            .with_io("127.0.0.1:0")
            .expect("io")
            .start()
            .expect("server");
        let address: SocketAddr = server.local_addr().expect("address");
        tokio::spawn(async move {
            while let Some(connection) = server.accept().await {
                drop(connection);
            }
        });

        let mut samples = Vec::with_capacity(HANDSHAKES);
        for _ in 0..HANDSHAKES {
            let provider = MtlsProvider::new_from_der(
                self.trust.clone(),
                self.player.chain(),
                self.player.key(),
            );
            let client = Client::builder()
                .with_tls(provider)
                .expect("tls")
                .with_io("127.0.0.1:0")
                .expect("io")
                .start()
                .expect("client");
            let connect = Connect::new(address).with_server_name("localhost");
            let started = Instant::now();
            let connection = tokio::time::timeout(Duration::from_secs(5), client.connect(connect))
                .await
                .expect("handshake in time")
                .expect("handshake");
            samples.push(started.elapsed().as_secs_f64() * 1000.0);
            drop(connection);
        }
        samples.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
        samples
    }

    fn report(&self, samples: &[f64]) {
        let median = samples[samples.len() / 2];
        let p95 = samples[(samples.len() * 95 / 100).min(samples.len() - 1)];
        println!(
            "{:<8} median_ms={:.3} p95_ms={:.3} chain_certs={} chain_bytes={}",
            self.label,
            median,
            p95,
            self.chain.len(),
            self.chain_bytes()
        );
    }
}

#[tokio::test]
#[ignore = "measurement: mise run test-server --test integration quic_connect_time -- --ignored --nocapture"]
async fn quic_connect_time_before_and_after() {
    let before = Setup::before();
    before.report(&before.measure().await);

    let bridged_fixture = CaBridgeFixture::upgraded().await;
    let bridged = Setup::bridged(&bridged_fixture).await;
    bridged.report(&bridged.measure().await);

    let retired_fixture = CaBridgeFixture::upgraded().await;
    let retired = Setup::retired(&retired_fixture).await;
    retired.report(&retired.measure().await);
}
