//! The WebSocket voice listener's TLS configuration: TLS 1.3 only, a CA-signed client
//! certificate required, and the voice protocol as the only ALPN.

use std::sync::Arc;

use bvc_server_lib::stream::session::WebSocketListener;
use bvc_server_lib::stream::session::ws::ReloadableCertResolver;
use common::rustls::Tls13ClientConfig;
use common::structs::network::VoiceProtocol;
use rustls::crypto::aws_lc_rs;
use rustls::version::TLS12;
use rustls::{
    CipherSuite, ClientConfig, NamedGroup, PeerIncompatible, ProtocolVersion, ServerConfig,
};
use tempfile::TempDir;

use crate::harness::{AcceptAnyServerCert, MemoryHandshake, Negotiated, TlsIdentity};

const NAME: &str = "bvc.test";

struct VoiceListener {
    config: Arc<ServerConfig>,
    identity: TlsIdentity,
    _dir: TempDir,
}

impl VoiceListener {
    fn new() -> Self {
        let identity = TlsIdentity::new(NAME);
        let dir = tempfile::tempdir().expect("temp dir");
        let certificate = dir.path().join("server.crt");
        let key = dir.path().join("server.key");
        std::fs::write(&certificate, &identity.leaf_pem).expect("write the certificate");
        std::fs::write(&key, &identity.leaf_key_pem).expect("write the key");

        let resolver = ReloadableCertResolver::load(
            certificate.to_str().expect("path"),
            key.to_str().expect("path"),
        )
        .expect("resolver");
        let config = WebSocketListener::server_config(resolver, vec![identity.ca_der.clone()])
            .expect("server config");

        Self {
            config: Arc::new(config),
            identity,
            _dir: dir,
        }
    }

    fn player_client(&self) -> Arc<ClientConfig> {
        let mut config = Tls13ClientConfig::new(
            Arc::new(AcceptAnyServerCert),
            Some((self.identity.chain.clone(), self.identity.key.clone_key())),
        )
        .expect("client config");
        config.alpn_protocols = vec![VoiceProtocol::ALPN.to_vec()];
        Arc::new(config)
    }
}

#[test]
fn the_voice_listener_refuses_tls12() {
    let listener = VoiceListener::new();
    let client = Arc::new(
        ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_protocol_versions(&[&TLS12])
            .expect("versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyServerCert))
            .with_no_client_auth(),
    );

    let outcome = MemoryHandshake::run(client, listener.config.clone(), NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}

#[test]
fn the_voice_listener_negotiates_x25519mlkem768_and_aes_256() {
    let listener = VoiceListener::new();

    let outcome = MemoryHandshake::run(listener.player_client(), listener.config.clone(), NAME);

    assert_eq!(
        outcome.client.unwrap(),
        Negotiated {
            version: ProtocolVersion::TLSv1_3,
            suite: CipherSuite::TLS13_AES_256_GCM_SHA384,
            group: NamedGroup::X25519MLKEM768,
        }
    );
}

#[test]
fn the_voice_listener_offers_only_the_voice_protocol() {
    let listener = VoiceListener::new();

    assert_eq!(
        listener.config.alpn_protocols,
        vec![VoiceProtocol::ALPN.to_vec()]
    );
}
