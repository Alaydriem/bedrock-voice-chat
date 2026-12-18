use std::net::{IpAddr, SocketAddr};

use serde::{Deserialize, Serialize};

use super::play_tsig::PlayTsigConfig;

// One secondary nameserver holding a copy of the play zone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaySecondaryConfig {
    // Addresses allowed to pull the zone by AXFR.
    pub transfer_from: Vec<IpAddr>,
    // Where the registry sends NOTIFY.
    pub notify: SocketAddr,
    // Where the registry asks the secondary for its SOA, to measure how far behind it is.
    // A hosted secondary often takes NOTIFY at one address and answers at another.
    #[serde(default)]
    pub query: Option<SocketAddr>,
    // This secondary's own transfer key. Absent uses `play.dns.tsig`.
    #[serde(default)]
    pub tsig: Option<PlayTsigConfig>,
}

impl PlaySecondaryConfig {
    // The address the freshness check queries: `query`, else `notify`.
    pub fn query_address(&self) -> SocketAddr {
        self.query.unwrap_or(self.notify)
    }
}
