use std::net::TcpListener;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bvc_launcher::roster::RosterEndpoint;
use rcgen::{CertificateParams, KeyPair};
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::version::TLS12;
use rustls::{PeerIncompatible, ServerConfig, ServerConnection};

/// A TLS 1.2-only server on a thread that reports how its handshake ended.
struct Tls12Server;

impl Tls12Server {
    fn config() -> Arc<ServerConfig> {
        let key = KeyPair::generate().expect("key");
        let certificate = CertificateParams::new(vec!["127.0.0.1".to_string()])
            .expect("params")
            .self_signed(&key)
            .expect("certificate");

        Arc::new(
            ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
                .with_protocol_versions(&[&TLS12])
                .expect("versions")
                .with_no_client_auth()
                .with_single_cert(
                    vec![certificate.der().clone()],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
                )
                .expect("server certificate"),
        )
    }

    fn start() -> (u16, mpsc::Receiver<rustls::Error>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("address").port();
        let config = Self::config();
        let (sender, receiver) = mpsc::channel();

        thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut connection = ServerConnection::new(config).expect("connection");
            loop {
                if connection.read_tls(&mut stream).unwrap_or(0) == 0 {
                    return;
                }
                if let Err(error) = connection.process_new_packets() {
                    let _ = connection.write_tls(&mut stream);
                    let _ = sender.send(error);
                    return;
                }
                let _ = connection.write_tls(&mut stream);
            }
        });

        (port, receiver)
    }
}

#[test]
fn the_roster_client_refuses_a_tls12_only_server() {
    let (port, receiver) = Tls12Server::start();
    let dir = tempfile::tempdir().unwrap();
    let variables = dir.path().join("variables.json");
    std::fs::write(
        &variables,
        format!(r#"{{"bvc_server":"https://127.0.0.1:{port}/","bvc_access_token":"bvc_test_secret"}}"#),
    )
    .unwrap();
    let endpoint = RosterEndpoint::from_variables(&variables).unwrap();

    let client = endpoint.client(Duration::from_secs(5)).unwrap();
    let outcome = client.post(endpoint.url("roster").unwrap()).send();

    assert!(outcome.is_err());
    assert_eq!(
        receiver.recv_timeout(Duration::from_secs(5)).unwrap(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}
