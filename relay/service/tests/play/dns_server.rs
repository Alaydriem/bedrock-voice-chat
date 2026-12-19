use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use bvc_relay_service::config::PlayDnsRateLimitConfig;
use bvc_relay_service::play::{PlayDnsServer, PlayError, PlayZone, PlayZoneEntry};
use bvc_relay_service::telemetry::RegistryUsageCounters;
use common::net::srv::{SrvFallback, SrvResolver, SrvResolverConfig};
use common::structs::network::{EndpointSource, ServerAddress};
use hickory_proto::op::{Message, OpCode, ResponseCode};
use hickory_proto::rr::{RData, RecordType};
use tokio_util::sync::CancellationToken;

use crate::harness::{DnsProbe, PlayFixture};

const LABEL: &str = "brave-otter-mesa";

async fn running(zone: Arc<PlayZone>) -> (SocketAddr, CancellationToken) {
    running_counted(zone, RegistryUsageCounters::new_shared()).await
}

async fn running_counted(
    zone: Arc<PlayZone>,
    usage: Arc<RegistryUsageCounters>,
) -> (SocketAddr, CancellationToken) {
    let server = PlayDnsServer::bind(zone, &["127.0.0.1:0".parse().expect("an address")], usage)
        .await
        .expect("binds");
    let address = server.local_addrs()[0];
    let cancel = CancellationToken::new();
    server.spawn(cancel.clone());
    (address, cancel)
}

fn zone() -> Arc<PlayZone> {
    PlayZone::new_shared(PlayFixture::ZONE.to_string(), PlayFixture::config().dns)
}

fn name(label: &str) -> String {
    format!("{label}.{}.", PlayFixture::ZONE)
}

fn v4() -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(198, 51, 100, 4))
}

#[tokio::test]
async fn a_published_v4_name_answers_a_with_ttl_60_and_aa() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &name(LABEL), RecordType::A).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
    assert!(reply.metadata.authoritative);
    assert_eq!(reply.answers.len(), 1);
    assert_eq!(reply.answers[0].ttl, 60);
    assert!(matches!(&reply.answers[0].data, RData::A(a) if a.0 == Ipv4Addr::new(198, 51, 100, 4)));
}

// The registry's DNS cost is reported by transport, type and answer code.
#[tokio::test]
async fn queries_are_counted_by_transport_type_and_code() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: Some(443) }, 1);
    let usage = RegistryUsageCounters::new_shared();
    usage.set_enabled(true);
    let (server, _cancel) = running_counted(zone, usage.clone()).await;

    DnsProbe::ask(server, &name(LABEL), RecordType::A).await;
    DnsProbe::ask(server, &format!("_bvc._tcp.{}", name(LABEL)), RecordType::SRV).await;
    DnsProbe::ask(server, "example.com.", RecordType::A).await;

    let counted = usage.take();
    assert_eq!(counted.dns_queries_udp, 3);
    assert_eq!(counted.dns_qtype_a, 2);
    assert_eq!(counted.dns_qtype_srv, 1);
    assert_eq!(counted.dns_rcode_refused, 1);
    assert_eq!(counted.dns_rcode_noerror, 2);
    assert!(counted.udp_response_bytes > 0);

    let again = usage.take();
    assert_eq!(again.dns_queries_udp, 0, "take resets the counts");
}

#[tokio::test]
async fn a_published_v6_name_answers_aaaa() {
    let zone = zone();
    let address = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 7);
    zone.publish(LABEL, PlayZoneEntry { address: IpAddr::V6(address), port: None }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &name(LABEL), RecordType::AAAA).await;

    assert_eq!(reply.answers.len(), 1);
    assert!(matches!(&reply.answers[0].data, RData::AAAA(a) if a.0 == address));
}

#[tokio::test]
async fn an_aaaa_query_for_a_v4_name_is_nodata_with_soa() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &name(LABEL), RecordType::AAAA).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
    assert!(reply.metadata.authoritative);
    assert!(reply.answers.is_empty());
    assert!(matches!(reply.authorities[0].data, RData::SOA(_)));
}

#[tokio::test]
async fn an_any_query_returns_the_address_record() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &name(LABEL), RecordType::ANY).await;

    assert_eq!(reply.answers.len(), 1);
    assert!(matches!(reply.answers[0].data, RData::A(_)));
}

#[tokio::test]
async fn an_unknown_name_is_nxdomain_with_soa() {
    let (server, _cancel) = running(zone()).await;

    let reply = DnsProbe::ask(server, &name("no-such-name"), RecordType::A).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NXDomain);
    assert!(reply.metadata.authoritative);
    assert!(matches!(reply.authorities[0].data, RData::SOA(_)));
}

#[tokio::test]
async fn an_srv_query_returns_the_published_port() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: Some(30001) }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &PlayFixture::service_name(LABEL), RecordType::SRV).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
    assert!(reply.metadata.authoritative);
    assert_eq!(reply.answers.len(), 1);
    assert_eq!(reply.answers[0].ttl, 60);
    assert!(matches!(
        &reply.answers[0].data,
        RData::SRV(srv) if srv.priority == 0
            && srv.weight == 0
            && srv.port == 30001
            && srv.target.to_string() == name(LABEL)
    ));
}

#[tokio::test]
async fn an_srv_query_for_a_label_without_a_port_is_empty() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &PlayFixture::service_name(LABEL), RecordType::SRV).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
    assert!(reply.answers.is_empty());
    assert!(matches!(reply.authorities[0].data, RData::SOA(_)));
}

#[tokio::test]
async fn an_a_query_at_the_service_name_is_empty() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: Some(30001) }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &PlayFixture::service_name(LABEL), RecordType::A).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
    assert!(reply.answers.is_empty());
    assert!(matches!(reply.authorities[0].data, RData::SOA(_)));
}

#[tokio::test]
async fn the_tcp_node_of_a_published_label_is_empty() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: Some(30001) }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(
        server,
        &format!("_tcp.{LABEL}.{}.", PlayFixture::ZONE),
        RecordType::SRV,
    )
    .await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
    assert!(reply.answers.is_empty());
    assert!(matches!(reply.authorities[0].data, RData::SOA(_)));
}

#[tokio::test]
async fn an_srv_query_for_an_unknown_label_is_nxdomain() {
    let (server, _cancel) = running(zone()).await;

    let reply = DnsProbe::ask(server, &PlayFixture::service_name("nobody"), RecordType::SRV).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NXDomain);
    assert!(matches!(reply.authorities[0].data, RData::SOA(_)));
}

#[tokio::test]
async fn a_zone_transfer_at_a_service_name_is_refused() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: Some(30001) }, 1);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &PlayFixture::service_name(LABEL), RecordType::AXFR).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::Refused);
}

#[tokio::test]
async fn a_withdrawn_name_is_nxdomain() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 1);
    zone.withdraw(LABEL, 2);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, &name(LABEL), RecordType::A).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NXDomain);
}

#[tokio::test]
async fn a_name_outside_the_zone_is_refused() {
    let (server, _cancel) = running(zone()).await;

    let reply = DnsProbe::ask(server, "www.example.com.", RecordType::A).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::Refused);
    assert!(!reply.metadata.authoritative);
}

// The warn line for a rejected signature is throttled; the refusal itself never is.
#[tokio::test]
async fn a_burst_of_bad_signatures_is_refused_every_time() {
    let config = PlayFixture::with_secondary(
        vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        "127.0.0.1:9".parse().expect("an address"),
    );
    let zone = PlayZone::new_shared(PlayFixture::ZONE.to_string(), config.dns);
    let (server, _cancel) = running(zone).await;
    let request = DnsProbe::signed_query(
        "play.bedrockvc.stream.",
        RecordType::SOA,
        &PlayFixture::wrong_signer(),
    );

    for _ in 0..20 {
        let reply = Message::from_vec(&DnsProbe::tcp(server, &request).await).expect("decodes");
        assert_eq!(reply.metadata.response_code, ResponseCode::Refused);
    }
}

fn limited(change: impl FnOnce(&mut PlayDnsRateLimitConfig)) -> Arc<PlayZone> {
    let mut dns = PlayFixture::config().dns;
    change(&mut dns.rate_limit);
    PlayZone::new_shared(PlayFixture::ZONE.to_string(), dns)
}

fn apex_soa() -> Vec<u8> {
    DnsProbe::query("play.bedrockvc.stream.", RecordType::SOA)
        .to_vec()
        .expect("encodes")
}

async fn over_udp(server: SocketAddr, request: &[u8]) -> Message {
    Message::from_vec(&DnsProbe::udp(server, request).await).expect("decodes")
}

#[tokio::test]
async fn udp_answers_over_the_rate_come_back_truncated_and_empty() {
    let zone = limited(|r| {
        r.responses_per_second = 2;
        r.slip = 1;
    });
    let (server, _cancel) = running(zone).await;

    let mut replies = Vec::new();
    for _ in 0..4 {
        replies.push(over_udp(server, &apex_soa()).await);
    }

    for reply in &replies[..2] {
        assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
        assert_eq!(reply.answers.len(), 1);
        assert!(!reply.metadata.truncation);
    }
    for reply in &replies[2..] {
        assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
        assert!(reply.metadata.truncation);
        assert!(reply.answers.is_empty());
    }
}

#[tokio::test]
async fn udp_answers_over_the_rate_with_slip_0_are_not_sent() {
    let zone = limited(|r| {
        r.responses_per_second = 1;
        r.slip = 0;
    });
    let (server, _cancel) = running(zone).await;

    let first = DnsProbe::udp_within(server, &apex_soa(), Duration::from_secs(5)).await;
    let second = DnsProbe::udp_within(server, &apex_soa(), Duration::from_millis(500)).await;

    assert!(first.is_some());
    assert!(second.is_none());
}

#[tokio::test]
async fn refused_answers_draw_on_the_error_bucket() {
    let zone = limited(|r| {
        r.errors_per_second = 1;
        r.slip = 1;
    });
    let (server, _cancel) = running(zone).await;
    let request = DnsProbe::query("www.example.com.", RecordType::A)
        .to_vec()
        .expect("encodes");

    let first = over_udp(server, &request).await;
    let second = over_udp(server, &request).await;

    assert_eq!(first.metadata.response_code, ResponseCode::Refused);
    assert!(!first.metadata.truncation);
    assert_eq!(second.metadata.response_code, ResponseCode::Refused);
    assert!(second.metadata.truncation);
}

// A resolver handed TC=1 retries over TCP, and must get the answer there.
#[tokio::test]
async fn tcp_is_never_rate_limited() {
    let zone = limited(|r| r.responses_per_second = 1);
    let (server, _cancel) = running(zone).await;

    for _ in 0..4 {
        let reply = Message::from_vec(&DnsProbe::tcp(server, &apex_soa()).await).expect("decodes");
        assert_eq!(reply.answers.len(), 1);
        assert!(!reply.metadata.truncation);
    }
}

// Secondaries poll the SOA over UDP with the transfer key.
#[tokio::test]
async fn a_signed_udp_query_is_never_rate_limited() {
    let mut config = PlayFixture::with_secondary(
        vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        "127.0.0.1:9".parse().expect("an address"),
    );
    config.dns.rate_limit.responses_per_second = 1;
    let zone = PlayZone::new_shared(PlayFixture::ZONE.to_string(), config.dns);
    let (server, _cancel) = running(zone).await;

    for _ in 0..4 {
        let request = DnsProbe::signed_query(
            "play.bedrockvc.stream.",
            RecordType::SOA,
            &PlayFixture::signer(),
        );
        let reply = over_udp(server, &request).await;
        assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
        assert_eq!(reply.answers.len(), 1);
        assert!(!reply.metadata.truncation);
    }
}

// RFC 8482: ANY gets one RRset, so the apex never answers with its largest response.
#[tokio::test]
async fn an_any_query_at_the_apex_answers_the_soa_alone() {
    let zone = zone();
    zone.load(Vec::new(), 7);
    let (server, _cancel) = running(zone).await;

    let reply = DnsProbe::ask(server, "play.bedrockvc.stream.", RecordType::ANY).await;

    assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
    assert_eq!(reply.answers.len(), 1);
    assert!(matches!(&reply.answers[0].data, RData::SOA(soa) if soa.serial == 7));
}

#[tokio::test]
async fn an_opcode_other_than_query_is_not_implemented() {
    let (server, _cancel) = running(zone()).await;
    let mut request = DnsProbe::query(&name(LABEL), RecordType::A);
    request.metadata.op_code = OpCode::Update;

    let reply = Message::from_vec(&DnsProbe::udp(server, &request.to_vec().expect("encodes")).await)
        .expect("decodes");

    assert_eq!(reply.metadata.response_code, ResponseCode::NotImp);
    assert!(reply.metadata.authoritative);
}

// Resolvers randomise the case of the name they ask for (0x20) and compare the echo, so
// the question has to come back byte for byte as it was sent.
#[tokio::test]
async fn mixed_case_and_trailing_dot_answer_and_echo_the_question() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 1);
    let (server, _cancel) = running(zone).await;
    let request = DnsProbe::query("Brave-Otter-Mesa.PLAY.bedrockvc.stream.", RecordType::A)
        .to_vec()
        .expect("encodes");

    let raw = DnsProbe::udp(server, &request).await;
    let reply = Message::from_vec(&raw).expect("decodes");

    assert_eq!(reply.answers.len(), 1);
    assert!(matches!(reply.answers[0].data, RData::A(_)));
    let question = request.len() - 12;
    assert_eq!(&raw[12..12 + question], &request[12..]);
}

#[tokio::test]
async fn the_zone_apex_answers_soa_and_ns() {
    let zone = zone();
    zone.load(Vec::new(), 42);
    let (server, _cancel) = running(zone).await;

    let soa = DnsProbe::ask(server, "play.bedrockvc.stream.", RecordType::SOA).await;
    let ns = DnsProbe::ask(server, "play.bedrockvc.stream.", RecordType::NS).await;

    assert!(matches!(&soa.answers[0].data, RData::SOA(soa) if soa.serial == 42));
    assert_eq!(ns.answers.len(), 2);
    assert!(ns.answers.iter().all(|r| matches!(r.data, RData::NS(_))));
}

#[tokio::test]
async fn tcp_answers_the_same_as_udp() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 1);
    let (server, _cancel) = running(zone).await;
    let request = DnsProbe::query(&name(LABEL), RecordType::A)
        .to_vec()
        .expect("encodes");

    let over_tcp = Message::from_vec(&DnsProbe::tcp(server, &request).await).expect("decodes");
    let over_udp = Message::from_vec(&DnsProbe::udp(server, &request).await).expect("decodes");

    assert_eq!(over_tcp.answers, over_udp.answers);
    assert_eq!(over_tcp.metadata.response_code, over_udp.metadata.response_code);
    assert!(over_tcp.metadata.authoritative);
}

// systemd-resolved holds 127.0.0.53:53. A registry that carried on without DNS would
// look healthy while no play name resolved.
#[tokio::test]
async fn a_taken_address_fails_bind_and_names_it() {
    let taken = tokio::net::UdpSocket::bind("127.0.0.1:0").await.expect("binds");
    let address = taken.local_addr().expect("an address");

    let error = match PlayDnsServer::bind(zone(), &[address], RegistryUsageCounters::new_shared()).await {
        Ok(_) => panic!("binding a taken address must fail"),
        Err(e) => e,
    };

    assert!(matches!(error, PlayError::Bind { .. }));
    assert!(error.to_string().contains(&address.to_string()));
}

#[tokio::test]
async fn a_lower_serial_is_ignored() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 10);
    zone.withdraw(LABEL, 9);

    assert_eq!(zone.lookup(LABEL), Some(PlayZoneEntry { address: v4(), port: None }));
    assert_eq!(zone.serial(), 10);
}

#[tokio::test]
async fn the_zone_announces_a_serial_change_once_it_grows() {
    let zone = zone();
    let mut changes = zone.subscribe();

    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: None }, 5);
    changes.changed().await.expect("a change");
    assert_eq!(*changes.borrow_and_update(), 5);

    zone.publish("other-name-here", PlayZoneEntry { address: v4(), port: None }, 5);
    assert!(!changes.has_changed().expect("open"));
}

#[tokio::test]
async fn the_client_resolver_reads_the_published_port() {
    let zone = zone();
    zone.publish(LABEL, PlayZoneEntry { address: v4(), port: Some(30001) }, 1);
    let (server, _cancel) = running(zone).await;
    let resolver = SrvResolver::new(SrvResolverConfig {
        nameservers: vec![server.to_string()],
        fallback: SrvFallback::None,
    });
    let address = ServerAddress::parse(&format!("https://{LABEL}.{}", PlayFixture::ZONE))
        .expect("a parseable address");

    let resolution = resolver.resolve(&address).await;

    assert_eq!(resolution.endpoint.port(), 30001);
    assert_eq!(resolution.endpoint.source(), EndpointSource::Srv);
}

#[tokio::test]
async fn the_client_resolver_falls_back_to_443_for_an_unpublished_label() {
    let (server, _cancel) = running(zone()).await;
    let resolver = SrvResolver::new(SrvResolverConfig {
        nameservers: vec![server.to_string()],
        fallback: SrvFallback::None,
    });
    let address = ServerAddress::parse(&format!("https://{LABEL}.{}", PlayFixture::ZONE))
        .expect("a parseable address");

    let resolution = resolver.resolve(&address).await;

    assert_eq!(resolution.endpoint.port(), 443);
    assert_eq!(resolution.endpoint.source(), EndpointSource::Default);
}
