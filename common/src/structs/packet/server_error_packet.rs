use serde::{Deserialize, Serialize};

use super::quic_network_packet_data::QuicNetworkPacketData;
use super::server_error_type::ServerErrorType;
use crate::response::api::config::{ProtocolCompatibility, ProtocolFault};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerErrorPacket {
    pub error_type: ServerErrorType,
    pub message: String,
}

impl ServerErrorPacket {
    /// The refusal a server sends a client whose protocol it cannot speak, or `None` when
    /// the two are compatible. The message names the side that has to update.
    pub fn for_protocol(check: &ProtocolCompatibility) -> Option<Self> {
        let client = &check.client_version;
        let server = &check.server_version;
        let message = match check.fault()? {
            ProtocolFault::ClientTooOld => format!(
                "Client version {client} is too old. Server requires {server}. Please update your client."
            ),
            ProtocolFault::ServerTooOld => format!(
                "Server version {server} is older than client version {client}. The server must be updated."
            ),
        };

        Some(Self {
            error_type: ServerErrorType::VersionIncompatible {
                client_version: client.clone(),
                server_version: server.clone(),
            },
            message,
        })
    }
}

impl TryFrom<QuicNetworkPacketData> for ServerErrorPacket {
    type Error = ();

    fn try_from(value: QuicNetworkPacketData) -> Result<Self, Self::Error> {
        match value {
            QuicNetworkPacketData::ServerError(s) => Ok(s),
            _ => Err(()),
        }
    }
}
