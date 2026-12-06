use std::net::SocketAddr;
use std::sync::Arc;

use common::Game;
use rustls::crypto::aws_lc_rs;
use rustls::version::TLS12;
use rustls::{PeerIncompatible, ServerConfig};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use crate::harness::TestServer;
use crate::harness::admin_api_client::AdminApiClient;
use crate::harness::tls_identity::TlsIdentity;
use crate::identity::Identity;

struct Tls12Server;

impl Tls12Server {
    // Answers one connection and returns the error its handshake ended with.
    async fn start(
        identity: &TlsIdentity,
    ) -> (SocketAddr, tokio::task::JoinHandle<rustls::Error>) {
        let config = Arc::new(
            ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
                .with_protocol_versions(&[&TLS12])
                .expect("versions")
                .with_no_client_auth()
                .with_single_cert(identity.chain.clone(), identity.key.clone_key())
                .expect("server certificate"),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("address");

        let task = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            match TlsAcceptor::from(config).accept(stream).await {
                Ok(_) => panic!("a TLS 1.3 client completed a TLS 1.2 handshake"),
                Err(e) => match e
                    .get_ref()
                    .and_then(|inner| inner.downcast_ref::<rustls::Error>())
                {
                    Some(error) => error.clone(),
                    None => rustls::Error::General(format!("handshake: {e}")),
                },
            }
        });

        (addr, task)
    }
}

struct AdminIdentity;

impl AdminIdentity {
    fn new(url: String, cert_pem: &str, key_pem: &str, ca_pem: &str) -> Identity {
        Identity {
            gamertag: "admin".to_string(),
            game: Game::Minecraft,
            server_url: url,
            cert_pem: cert_pem.to_string(),
            key_pem: key_pem.to_string(),
            ca_pem: ca_pem.to_string(),
            cert_not_after: None,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_admin_client_refuses_a_tls12_only_server() {
    let tls = TlsIdentity::new("127.0.0.1");
    let (addr, server) = Tls12Server::start(&tls).await;

    let identity = AdminIdentity::new(
        format!("https://{addr}"),
        &tls.leaf_pem,
        &tls.leaf_key_pem,
        &tls.ca_pem,
    );
    let client = AdminApiClient::new(&identity).expect("client builds");
    let outcome = client.introspect().await;

    assert!(outcome.is_err());
    assert_eq!(
        server.await.unwrap(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_admin_client_still_works_against_the_api() {
    let env = TestServer::start().await.unwrap();
    let identity = AdminIdentity::new(
        env.base_url.clone(),
        &env.admin_cert,
        &env.admin_key,
        &env.ca_pem,
    );

    let client = AdminApiClient::new(&identity).expect("client builds");

    assert!(client.introspect().await.is_ok());
}
