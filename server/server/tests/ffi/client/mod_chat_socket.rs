use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bvc_server_lib::ffi::client::{ModChatSocket, ModClient, ModClientOptions};
use common::net::srv::{SrvFallback, SrvResolverConfig};
use common::structs::mod_client::{ModChatDrain, ModChatSocketState, ModClientConfig};

use super::play_chain::TestCa;
use super::tls_listener::TlsListener;

const PLAY_NAME: &str = "brave-otter.play.bedrockvc.stream";

struct Fixture;

impl Fixture {
    fn client(port: u16, ca: &TestCa) -> ModClient {
        let loopback: SocketAddr = "127.0.0.1:0".parse().expect("a loopback address");
        ModClient::new(
            ModClientConfig {
                server: format!("https://{PLAY_NAME}:{port}"),
                access_token: "test-access-token".to_string(),
            },
            ModClientOptions::new(
                vec![ca.root()],
                vec![(PLAY_NAME.to_string(), loopback)],
                SrvResolverConfig {
                    nameservers: vec!["127.0.0.1:9".to_string()],
                    fallback: SrvFallback::None,
                },
                Vec::new(),
            ),
        )
        .expect("a client")
    }

    // Drains until `done` holds or five seconds pass, collecting every frame on the way.
    fn drain_until(socket: &ModChatSocket, done: impl Fn(&[String], &ModChatSocketState) -> bool) -> ModChatDrain {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut frames = Vec::new();
        loop {
            let drain = socket.drain();
            frames.extend(drain.frames);
            if done(&frames, &drain.state) || Instant::now() > deadline {
                return ModChatDrain {
                    frames,
                    state: drain.state,
                };
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn frames_flow_both_ways() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start_echo(ca.leaf(&[PLAY_NAME]));
    let client = Fixture::client(listener.port(), &ca);

    let socket = ModChatSocket::open(&client).expect("an open socket");
    socket.send("{\"t\":\"hello\"}".to_string()).expect("a queued frame");
    let drain = Fixture::drain_until(&socket, |frames, _| !frames.is_empty());

    assert_eq!(drain.frames, vec!["{\"t\":\"hello\"}".to_string()]);
    assert_eq!(drain.state, ModChatSocketState::Open);
    socket.close();
}

#[test]
fn the_bearer_token_and_path_reach_the_server() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start_echo(ca.leaf(&[PLAY_NAME]));
    let client = Fixture::client(listener.port(), &ca);

    let socket = ModChatSocket::open(&client).expect("an open socket");

    let seen = listener.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].path, "/api/websocket/chat");
    assert_eq!(seen[0].authorization.as_deref(), Some("Bearer test-access-token"));
    socket.close();
}

#[test]
fn a_server_close_is_reported() {
    let ca = TestCa::play_root();
    let listener = TlsListener::start_closing(ca.leaf(&[PLAY_NAME]));
    let client = Fixture::client(listener.port(), &ca);

    let socket = ModChatSocket::open(&client).expect("an open socket");
    socket.send("{\"t\":\"hello\"}".to_string()).expect("a queued frame");
    let drain = Fixture::drain_until(&socket, |_, state| *state != ModChatSocketState::Open);

    assert_eq!(drain.state, ModChatSocketState::Closed);
    assert!(socket.send("late".to_string()).is_err());
}

// The listener's backlog completes the TCP connect, and nothing ever answers the TLS
// handshake.
#[test]
fn a_server_that_stalls_after_connect_times_out() {
    let ca = TestCa::play_root();
    let stalled = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a loopback listener");
    let port = stalled.local_addr().expect("a bound address").port();
    let client = Fixture::client(port, &ca);

    let started = Instant::now();
    let error = ModChatSocket::open(&client).err().expect("the dial fails");

    assert_eq!(error.kind(), "timeout");
    assert!(started.elapsed() < Duration::from_secs(15));
}

#[test]
fn an_untrusted_chain_never_opens() {
    let trusted = TestCa::play_root();
    let unrelated = TestCa::unrelated_root();
    let listener = TlsListener::start_echo(unrelated.leaf(&[PLAY_NAME]));
    let client = Fixture::client(listener.port(), &trusted);

    let error = ModChatSocket::open(&client).err().expect("the dial fails");

    assert!(error.kind().starts_with("certificate_"));
    assert!(listener.seen().is_empty());
}
