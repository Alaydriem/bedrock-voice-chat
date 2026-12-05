use std::net::TcpListener;
use std::time::Duration;

use bvc_client_lib::EndpointBreaker;
use bvc_client_lib::network::{ConnectionReset, DefaultPortProbe, ServerEndpointService};
use common::net::srv::{SrvFallback, SrvResolver, SrvResolverConfig};

use super::{DnsResponder, DnsScript};

struct Fixture;

impl Fixture {
    fn service(responder: &DnsResponder, ports: Vec<u16>) -> ServerEndpointService {
        ServerEndpointService::new(
            SrvResolver::new(SrvResolverConfig {
                nameservers: vec![responder.nameserver()],
                fallback: SrvFallback::None,
            }),
            DefaultPortProbe::new(ports, Duration::from_millis(1500)),
        )
    }

    fn open_breaker(server: &str) {
        let breaker = EndpointBreaker::for_endpoint(server);
        for _ in 0..5 {
            breaker.on_transport_failure();
        }
        assert!(!breaker.allow());
    }
}

// The case a restart used to be the only cure for: the breaker is holding a cooldown, so
// every ticket request fails without touching the network.
#[tokio::test]
async fn a_reset_reopens_the_breaker_and_resolves_again() {
    const SERVER: &str = "https://127.0.0.1";
    let responder = DnsResponder::start(DnsScript::NxDomain).await;
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a loopback listener");
    let port = listener.local_addr().expect("a bound address").port();
    let service = Fixture::service(&responder, vec![port]);
    Fixture::open_breaker(SERVER);

    ConnectionReset::run(&service, SERVER)
        .await
        .expect("the reset resolves the server again");

    assert!(EndpointBreaker::for_endpoint(SERVER).allow());
    assert_eq!(
        service.resolve_base_or_identity(SERVER).await,
        format!("https://127.0.0.1:{port}")
    );
}

// During an outage nothing resolves, and the reset says so; the breaker is cleared anyway so
// the next request reaches the network the moment it is back.
#[tokio::test]
async fn a_reset_that_cannot_resolve_still_closes_the_breaker() {
    const SERVER: &str = "https://localhost";
    let responder = DnsResponder::start(DnsScript::NxDomain).await;
    let service = Fixture::service(&responder, Vec::new());
    Fixture::open_breaker(SERVER);

    assert!(ConnectionReset::run(&service, SERVER).await.is_err());
    assert!(EndpointBreaker::for_endpoint(SERVER).allow());
}
