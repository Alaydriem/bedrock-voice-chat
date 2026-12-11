use std::net::{SocketAddr, TcpListener as StdTcpListener};

use bvc_server_lib::ffi::client::{ModClient, ModClientOptions};
use common::net::srv::{SrvFallback, SrvResolverConfig};
use common::structs::mod_client::{ModClientConfig, ModHttpRequest};

use super::play_chain::TestCa;
use super::srv_responder::SrvResponder;
use super::tls_listener::{TlsListener, TlsVersions};

const PLAY_NAME: &str = "brave-otter.play.bedrockvc.stream";
const OTHER_PLAY_NAME: &str = "quiet-heron.play.bedrockvc.stream";
const ORDINARY_NAME: &str = "voice.example.test";
const TOKEN: &str = "test-access-token";

struct Fixture;

impl Fixture {
    fn loopback() -> SocketAddr {
        "127.0.0.1:0".parse().expect("a loopback address")
    }

    // A nameserver nothing answers on: an explicit port never asks it.
    fn silent_resolver() -> SrvResolverConfig {
        SrvResolverConfig {
            nameservers: vec!["127.0.0.1:9".to_string()],
            fallback: SrvFallback::None,
        }
    }

    fn client_with(server: &str, ca: &TestCa, resolver: SrvResolverConfig) -> ModClient {
        let host = server
            .trim_start_matches("https://")
            .split([':', '/'])
            .next()
            .expect("a host")
            .to_string();
        let options = ModClientOptions::new(
            vec![ca.root()],
            vec![(host, Self::loopback())],
            resolver,
            Vec::new(),
        );
        ModClient::new(
            ModClientConfig {
                server: server.to_string(),
                access_token: TOKEN.to_string(),
            },
            options,
        )
        .expect("a client")
    }

    fn client(server: &str, ca: &TestCa) -> ModClient {
        Self::client_with(server, ca, Self::silent_resolver())
    }

    fn get(path: &str) -> ModHttpRequest {
        ModHttpRequest {
            method: "GET".to_string(),
            path: path.to_string(),
            body: None,
            accept: Some("application/json".to_string()),
            content_type: None,
        }
    }

    fn kind(client: &ModClient) -> &'static str {
        client
            .request(Self::get("/api/config"))
            .expect_err("the request fails")
            .kind()
    }
}

#[test]
fn a_play_chain_is_trusted() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start(ca.leaf(&[PLAY_NAME]), TlsVersions::Tls13, 200, "{\"ok\":true}");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}", listener.port()), &ca);

    let response = client.request(Fixture::get("/api/config")).expect("a response");

    assert_eq!(response.status, 200);
    assert_eq!(response.body, "{\"ok\":true}");
}

#[test]
fn every_request_carries_the_bearer_token() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start(ca.leaf(&[PLAY_NAME]), TlsVersions::Tls13, 200, "");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}", listener.port()), &ca);

    client.request(Fixture::get("/api/config")).expect("a response");

    let seen = listener.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].authorization.as_deref(), Some("Bearer test-access-token"));
}

#[test]
fn an_error_status_is_a_response() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start(ca.leaf(&[PLAY_NAME]), TlsVersions::Tls13, 500, "broken");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}", listener.port()), &ca);

    let response = client.request(Fixture::get("/api/config")).expect("a response");

    assert_eq!(response.status, 500);
    assert_eq!(response.body, "broken");
}

#[test]
fn a_trailing_slash_does_not_double_the_path() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start(ca.leaf(&[PLAY_NAME]), TlsVersions::Tls13, 200, "");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}/", listener.port()), &ca);

    client.request(Fixture::get("/api/config")).expect("a response");

    assert_eq!(listener.seen()[0].path, "/api/config");
}

#[test]
fn an_unrelated_root_is_untrusted() {
    let trusted = TestCa::play_root();
    let unrelated = TestCa::unrelated_root();
    let listener =
        TlsListener::start(unrelated.leaf(&[ORDINARY_NAME]), TlsVersions::Tls13, 200, "");
    let client = Fixture::client(&format!("https://{ORDINARY_NAME}:{}", listener.port()), &trusted);

    assert_eq!(Fixture::kind(&client), "certificate_untrusted");
}

#[test]
fn a_tls12_only_server_is_reported() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start(ca.leaf(&[PLAY_NAME]), TlsVersions::Tls12Only, 200, "");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}", listener.port()), &ca);

    assert_eq!(Fixture::kind(&client), "tls13_unsupported");
}

#[test]
fn a_certificate_for_another_name_is_a_mismatch() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start(ca.leaf(&[OTHER_PLAY_NAME]), TlsVersions::Tls13, 200, "");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}", listener.port()), &ca);

    assert_eq!(Fixture::kind(&client), "certificate_name_mismatch");
}

#[test]
fn an_expired_certificate_is_reported() {
    let ca = TestCa::play_root();
    let listener =
        TlsListener::start(ca.expired_leaf(&[PLAY_NAME]), TlsVersions::Tls13, 200, "");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}", listener.port()), &ca);

    assert_eq!(Fixture::kind(&client), "certificate_expired");
}

#[test]
fn a_play_root_cannot_vouch_for_an_ordinary_name() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start(ca.leaf(&[ORDINARY_NAME]), TlsVersions::Tls13, 200, "");
    let client = Fixture::client(&format!("https://{ORDINARY_NAME}:{}", listener.port()), &ca);

    assert!(Fixture::kind(&client).starts_with("certificate_"));
}

#[test]
fn an_ordinary_chain_cannot_vouch_for_a_play_name() {
    let trusted = TestCa::play_root();
    let unrelated = TestCa::unrelated_root();
    let listener = TlsListener::start(unrelated.leaf(&[PLAY_NAME]), TlsVersions::Tls13, 200, "");
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{}", listener.port()), &trusted);

    assert!(Fixture::kind(&client).starts_with("certificate_"));
}

#[test]
fn a_refused_port_is_connect() {
    let ca = TestCa::play_root();
    let port = {
        let listener = StdTcpListener::bind(("127.0.0.1", 0)).expect("a loopback listener");
        listener.local_addr().expect("a bound address").port()
    };
    let client = Fixture::client(&format!("https://{PLAY_NAME}:{port}"), &ca);

    assert_eq!(Fixture::kind(&client), "connect");
}

// A server that moved ports between restarts is found again after one failed request,
// without restarting the mod.
#[test]
fn a_moved_port_is_found_after_a_connection_failure() {
    let ca = TestCa::play_root();
    let first = TlsListener::start(ca.leaf(&[PLAY_NAME]), TlsVersions::Tls13, 200, "first");
    let second = TlsListener::start(ca.leaf(&[PLAY_NAME]), TlsVersions::Tls13, 200, "second");
    let responder = SrvResponder::start(first.port());
    let client = Fixture::client_with(
        &format!("https://{PLAY_NAME}"),
        &ca,
        SrvResolverConfig {
            nameservers: vec![responder.nameserver()],
            fallback: SrvFallback::None,
        },
    );

    let before = client.request(Fixture::get("/api/config")).expect("the first port answers");
    drop(first);
    responder.answer_with(second.port());
    let failed = client.request(Fixture::get("/api/config"));
    let after = client.request(Fixture::get("/api/config")).expect("the second port answers");

    assert_eq!(before.body, "first");
    assert_eq!(failed.expect_err("the old port is gone").kind(), "connect");
    assert_eq!(after.body, "second");
}
