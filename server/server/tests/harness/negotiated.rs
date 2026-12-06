use rustls::{CipherSuite, ClientConnection, NamedGroup, ProtocolVersion};

/// What a finished handshake settled on, as the client sees it.
#[derive(Debug, PartialEq)]
pub struct Negotiated {
    pub version: ProtocolVersion,
    pub suite: CipherSuite,
    pub group: NamedGroup,
}

impl Negotiated {
    pub fn read(client: &ClientConnection) -> Option<Self> {
        Some(Self {
            version: client.protocol_version()?,
            suite: client.negotiated_cipher_suite()?.suite(),
            group: client.negotiated_key_exchange_group()?.name(),
        })
    }
}
