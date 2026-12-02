use super::Pseudonym;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

/// What kind of address a server was reached at. Identifies no one, and separates CGNAT,
/// LAN and hosted servers when diagnosing.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Hash, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub enum ServerKind {
    PlayZone,
    Domain,
    Ipv4Public,
    Ipv4Private,
    Ipv6,
    Loopback,
}

impl ServerKind {
    const PLAY_ZONE_SUFFIX: &'static str = ".play.bedrockvc.stream";

    pub fn of(address: &str) -> ServerKind {
        let host = Pseudonym::normalize_host(address).unwrap_or_default();

        if host == "localhost" {
            return ServerKind::Loopback;
        }

        match host.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) => {
                let [a, b, ..] = ip.octets();
                if ip.is_loopback() {
                    ServerKind::Loopback
                } else if ip.is_private() || ip.is_link_local() || (a == 100 && (64..128).contains(&b)) {
                    ServerKind::Ipv4Private
                } else {
                    ServerKind::Ipv4Public
                }
            }
            Ok(IpAddr::V6(ip)) if ip.is_loopback() => ServerKind::Loopback,
            Ok(IpAddr::V6(_)) => ServerKind::Ipv6,
            Err(_) if host.ends_with(Self::PLAY_ZONE_SUFFIX) => ServerKind::PlayZone,
            Err(_) => ServerKind::Domain,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ServerKind::PlayZone => "play_zone",
            ServerKind::Domain => "domain",
            ServerKind::Ipv4Public => "ipv4_public",
            ServerKind::Ipv4Private => "ipv4_private",
            ServerKind::Ipv6 => "ipv6",
            ServerKind::Loopback => "loopback",
        }
    }
}
