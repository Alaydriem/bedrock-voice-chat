use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::ProtocolFault;
use crate::structs::packet::PacketType;

/// Whether this client can speak to a server.
///
/// Separate from reachability on purpose: a server can answer perfectly and still be
/// unusable, and "nothing at that address" and "that server speaks a different
/// protocol" send someone to entirely different places.
///
/// A major is a new protocol, so the majors must match in both directions. A minor adds
/// protocol without changing what exists, so a client at or above the server's minor is
/// compatible and a client below it must update. A patch does not change the wire format
/// and is not compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct ProtocolCompatibility {
    pub server_version: String,
    pub client_version: String,
    pub compatible: bool,
    /// True when the client is behind, which is the case an update can fix.
    pub client_too_old: bool,
}

impl ProtocolCompatibility {
    pub fn between(server_version: &str, client_version: &str) -> Self {
        let server = Self::major_minor(server_version);
        let client = Self::major_minor(client_version);

        Self {
            server_version: server_version.to_string(),
            client_version: client_version.to_string(),
            compatible: server.0 == client.0 && client.1 >= server.1,
            client_too_old: client < server,
        }
    }

    /// Whether a compatible server knows the protocol added in `minor` of its major.
    pub fn server_has_minor(&self, minor: u32) -> bool {
        self.compatible && Self::major_minor(&self.server_version).1 >= minor
    }

    /// Whether the server can decode a packet of this type.
    pub fn server_reads(&self, packet: &PacketType) -> bool {
        self.server_has_minor(packet.minor_introduced())
    }

    /// Which side is behind for an incompatible pair, or `None` when they match.
    pub fn fault(&self) -> Option<ProtocolFault> {
        match (self.compatible, self.client_too_old) {
            (true, _) => None,
            (false, true) => Some(ProtocolFault::ClientTooOld),
            (false, false) => Some(ProtocolFault::ServerTooOld),
        }
    }

    fn major_minor(version: &str) -> (u32, u32) {
        let mut parts = version.split('.').filter_map(|part| part.parse().ok());
        (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
    }
}
