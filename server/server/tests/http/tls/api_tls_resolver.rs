use std::net::SocketAddr;
use std::sync::Arc;

use bvc_server_lib::http::tls::ApiTlsResolver;
use rustls::pki_types::ServerName;
use rustls::server::{Acceptor, ResolvesServerCertUsingSni};
use rustls::{CipherSuite, ClientConnection, NamedGroup, ProtocolVersion, ServerConfig};

use crate::harness::{Negotiated, TestServer, TlsProbe};

fn address(env: &TestServer) -> SocketAddr {
    env.base_url
        .trim_start_matches("https://")
        .parse()
        .expect("the test server address")
}

fn expected() -> Negotiated {
    Negotiated {
        version: ProtocolVersion::TLSv1_3,
        suite: CipherSuite::TLS13_AES_256_GCM_SHA384,
        group: NamedGroup::X25519MLKEM768,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_api_refuses_tls12() {
    let env = TestServer::start().await.expect("test server");

    let outcome = TlsProbe::handshake(address(&env), "localhost", TlsProbe::tls12_only()).await;

    assert_eq!(
        outcome,
        Err(rustls::Error::AlertReceived(
            rustls::AlertDescription::ProtocolVersion
        ))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_api_refuses_tls12_for_an_unknown_server_name() {
    let env = TestServer::start().await.expect("test server");

    let outcome =
        TlsProbe::handshake(address(&env), "unknown.invalid", TlsProbe::tls12_only()).await;

    assert_eq!(
        outcome,
        Err(rustls::Error::AlertReceived(
            rustls::AlertDescription::ProtocolVersion
        ))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_api_negotiates_x25519mlkem768_and_aes_256() {
    let env = TestServer::start().await.expect("test server");

    let outcome = TlsProbe::handshake(address(&env), "localhost", TlsProbe::tls13()).await;

    assert_eq!(outcome, Ok(expected()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_api_serves_an_unknown_server_name_with_the_bvc_config() {
    let env = TestServer::start().await.expect("test server");

    let outcome = TlsProbe::handshake(address(&env), "unknown.invalid", TlsProbe::tls13()).await;

    assert_eq!(outcome, Ok(expected()));
}

fn distinct_config() -> Arc<ServerConfig> {
    Arc::new(
        ApiTlsResolver::tls12_config(Arc::new(ResolvesServerCertUsingSni::new()))
            .expect("a server configuration"),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_replaced_config_is_used_by_the_next_handshake() {
    let config_a = distinct_config();
    let config_b = distinct_config();
    let resolver = ApiTlsResolver::new_shared(config_a.clone());

    let client = ClientConnection::new(
        TlsProbe::tls13(),
        ServerName::try_from("localhost").expect("server name"),
    )
    .expect("client connection");
    let mut client = client;
    let mut hello = Vec::new();
    client.write_tls(&mut hello).expect("client hello");

    let mut acceptor = Acceptor::default();
    acceptor
        .read_tls(&mut hello.as_slice())
        .expect("acceptor read");
    let accepted = acceptor
        .accept()
        .expect("a valid hello")
        .expect("a complete hello");

    let first = rocket::tls::Resolver::resolve(&*resolver, accepted.client_hello())
        .await
        .expect("a configuration");
    assert!(Arc::ptr_eq(&first, &config_a));

    resolver.replace(config_b.clone());

    let second = rocket::tls::Resolver::resolve(&*resolver, accepted.client_hello())
        .await
        .expect("a configuration");
    assert!(Arc::ptr_eq(&second, &config_b));
}
