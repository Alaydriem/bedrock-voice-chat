use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use bvc_relay_service::config::PlayDnsConfig;
use bvc_relay_service::play::{PlayDnsServer, PlayZone};
use hickory_proto::op::{Message, ResponseCode};
use hickory_proto::rr::RecordType;
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

use crate::harness::{DnsProbe, PlayFixture};

// Well under the 5 s idle timeout, so only an immediate close passes.
const CLOSE_WAIT: Duration = Duration::from_secs(2);

async fn running(change: impl FnOnce(&mut PlayDnsConfig)) -> (SocketAddr, CancellationToken) {
    let mut dns = PlayFixture::config().dns;
    change(&mut dns);
    let zone = PlayZone::new_shared(PlayFixture::ZONE.to_string(), dns);
    let server = PlayDnsServer::bind(
        zone,
        &["127.0.0.1:0".parse().expect("an address")],
        bvc_relay_service::telemetry::RegistryUsageCounters::new_shared(),
    )
        .await
        .expect("binds");
    let address = server.local_addrs()[0];
    let cancel = CancellationToken::new();
    server.spawn(cancel.clone());
    (address, cancel)
}

fn apex_soa() -> Vec<u8> {
    DnsProbe::query("play.bedrockvc.stream.", RecordType::SOA)
        .to_vec()
        .expect("encodes")
}

fn answered(reply: Option<Vec<u8>>) -> bool {
    reply.is_some_and(|raw| {
        Message::from_vec(&raw).is_ok_and(|m| m.metadata.response_code == ResponseCode::NoError)
    })
}

fn loopback(last: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(127, 0, 0, last))
}

// A secondary keeps a connection open per transfer and per SOA check; the caps meant for
// the public must not cut it off.
#[tokio::test]
async fn a_secondary_is_served_past_the_per_source_cap() {
    let (server, _cancel) = running(|dns| {
        dns.tcp.max_connections = 8;
        dns.tcp.max_connections_per_source = 1;
        dns.rate_limit.ipv4_prefix_bits = 32;
        dns.secondaries = vec![bvc_relay_service::config::PlaySecondaryConfig {
            transfer_from: vec![loopback(5)],
            notify: "127.0.0.5:53".parse().expect("an address"),
            query: None,
            tsig: Some(PlayFixture::tsig(PlayFixture::TSIG_NAME, PlayFixture::TSIG_SECRET)),
        }];
    })
    .await;

    let mut connections = Vec::new();
    for _ in 0..3 {
        connections.push(DnsProbe::connect_from(loopback(5), server).await);
    }
    for connection in &mut connections {
        assert!(answered(DnsProbe::ask_on(connection, &apex_soa()).await));
    }

    let mut first = DnsProbe::connect_from(loopback(6), server).await;
    assert!(answered(DnsProbe::ask_on(&mut first, &apex_soa()).await));
    let mut second = DnsProbe::connect_from(loopback(6), server).await;
    assert!(DnsProbe::closed_within(&mut second, &apex_soa(), CLOSE_WAIT).await);
}

#[tokio::test]
async fn a_connection_over_the_per_source_cap_is_closed_without_an_answer() {
    let (server, _cancel) = running(|dns| {
        dns.tcp.max_connections = 8;
        dns.tcp.max_connections_per_source = 2;
    })
    .await;

    let mut first = DnsProbe::connect(server).await;
    let mut second = DnsProbe::connect(server).await;
    assert!(answered(DnsProbe::ask_on(&mut first, &apex_soa()).await));
    assert!(answered(DnsProbe::ask_on(&mut second, &apex_soa()).await));

    let mut third = DnsProbe::connect(server).await;
    assert!(DnsProbe::closed_within(&mut third, &apex_soa(), CLOSE_WAIT).await);
}

// Each source is its own /32 here, so only the total can refuse the third.
#[tokio::test]
async fn a_connection_over_the_total_cap_is_closed() {
    let (server, _cancel) = running(|dns| {
        dns.tcp.max_connections = 2;
        dns.tcp.max_connections_per_source = 2;
        dns.rate_limit.ipv4_prefix_bits = 32;
    })
    .await;

    let mut first = DnsProbe::connect_from(loopback(1), server).await;
    let mut second = DnsProbe::connect_from(loopback(2), server).await;
    assert!(answered(DnsProbe::ask_on(&mut first, &apex_soa()).await));
    assert!(answered(DnsProbe::ask_on(&mut second, &apex_soa()).await));

    let mut third = DnsProbe::connect_from(loopback(3), server).await;
    assert!(DnsProbe::closed_within(&mut third, &apex_soa(), CLOSE_WAIT).await);
}

#[tokio::test]
async fn closing_a_connection_frees_its_slot() {
    let (server, _cancel) = running(|dns| dns.tcp.max_connections_per_source = 1).await;

    let mut first = DnsProbe::connect(server).await;
    assert!(answered(DnsProbe::ask_on(&mut first, &apex_soa()).await));
    drop(first);

    // The server sees the close a moment after the client makes it.
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let mut next = DnsProbe::connect(server).await;
        if answered(DnsProbe::ask_on(&mut next, &apex_soa()).await) {
            break;
        }
        assert!(Instant::now() < deadline, "the slot was not given back");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn one_connection_answers_several_queries_in_turn() {
    let (server, _cancel) = running(|_| {}).await;
    let mut stream = DnsProbe::connect(server).await;

    for _ in 0..3 {
        assert!(answered(DnsProbe::ask_on(&mut stream, &apex_soa()).await));
    }
}

#[tokio::test]
async fn a_connection_idle_past_the_timeout_is_closed() {
    let (server, _cancel) = running(|_| {}).await;
    let mut stream = DnsProbe::connect(server).await;
    let mut byte = [0u8; 1];

    let read = tokio::time::timeout(Duration::from_secs(7), stream.read(&mut byte))
        .await
        .expect("the server closes the connection within 7 s");

    assert!(matches!(read, Ok(0) | Err(_)));
}
