//! How far behind each play-zone secondary is.

use std::net::SocketAddr;
use std::sync::Arc;

use bvc_relay_service::config::{PlayConfig, PlaySecondaryConfig};
use bvc_relay_service::play::{PlayDnsServer, PlayFreshnessBoard, PlayFreshnessChecker, PlayZone};
use bvc_relay_service::telemetry::RegistryUsageCounters;
use tokio_util::sync::CancellationToken;

use crate::harness::PlayFixture;

// A DNS server holding the play zone at `serial`, standing in for a secondary.
async fn secondary_at(serial: u32) -> (SocketAddr, CancellationToken) {
    let config = PlayFixture::config();
    let zone = PlayZone::new_shared(config.zone.clone(), config.dns.clone());
    zone.load(Vec::new(), serial);
    let server = PlayDnsServer::bind(zone, &["127.0.0.1:0".parse().expect("an address")], RegistryUsageCounters::new_shared())
        .await
        .expect("binds");
    let address = server.local_addrs()[0];
    let cancel = CancellationToken::new();
    server.spawn(cancel.clone());
    (address, cancel)
}

// A loopback port with nothing behind it.
async fn silent_address() -> SocketAddr {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.expect("binds");
    let address = socket.local_addr().expect("an address");
    drop(socket);
    address
}

fn secondary(query: SocketAddr) -> PlaySecondaryConfig {
    PlaySecondaryConfig {
        transfer_from: vec![query.ip()],
        notify: query,
        query: Some(query),
        tsig: None,
    }
}

#[tokio::test]
async fn current_lagging_and_unreachable_secondaries() {
    let (current, _a) = secondary_at(1000).await;
    let (lagging, _b) = secondary_at(997).await;
    let unreachable = silent_address().await;

    let mut config: PlayConfig = PlayFixture::config();
    config.dns.secondaries = vec![secondary(current), secondary(lagging), secondary(unreachable)];
    let primary = PlayZone::new_shared(config.zone.clone(), config.dns.clone());
    primary.load(Vec::new(), 1000);
    let board = Arc::new(PlayFreshnessBoard::new(3));

    PlayFreshnessChecker::new(primary, &config.dns).check_once(&board).await;

    let freshness = board.snapshot();
    assert_eq!(freshness[0].serial_lag, Some(0));
    assert!(freshness[0].reachable);
    assert_eq!(freshness[0].last_in_sync_secs_ago, Some(0));
    assert_eq!(freshness[1].serial_lag, Some(3));
    assert!(freshness[1].reachable);
    assert_eq!(freshness[1].last_in_sync_secs_ago, None);
    assert!(!freshness[2].reachable);
    assert_eq!(freshness[2].serial_lag, None);
}

#[test]
fn a_secondary_ahead_of_the_primary_reads_as_no_lag() {
    let board = PlayFreshnessBoard::new(1);

    board.record(0, 5, Some(7), std::time::Instant::now());

    assert_eq!(board.snapshot()[0].serial_lag, Some(0));
}
