/// Reads the `supported_versions` extension of a ClientHello.
///
/// `rustls::server::Acceptor` exposes no accessor for it, so the demultiplexer reads it
/// from the buffered bytes itself.
pub struct ClientHelloVersions;

impl ClientHelloVersions {
    const HANDSHAKE_RECORD: u8 = 0x16;
    const CLIENT_HELLO: u8 = 0x01;
    const SUPPORTED_VERSIONS: u16 = 0x002b;
    const TLS13: u16 = 0x0304;
    const RECORD_HEADER: usize = 5;
    const HANDSHAKE_HEADER: usize = 4;
    // legacy_version (2) and random (32)
    const FIXED_HELLO_PREFIX: usize = 34;

    /// True when the hello offers TLS 1.3, or cannot be read.
    ///
    /// `records` is the hello as it came off the wire, in one or more handshake records.
    /// A malformed, short or truncated hello answers `true`, so it reaches the strict API
    /// listener and is refused there. A hello with no `supported_versions` extension
    /// answers `false`: a TLS 1.3 client always sends one.
    pub fn offers_tls13(records: &[u8]) -> bool {
        let body = Self::handshake_body(records);
        Self::parse(&body).unwrap_or(true)
    }

    // The payloads of the leading handshake records, joined. A record cut short by the end
    // of the input contributes what is there, and the parse then runs out of bytes.
    fn handshake_body(records: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        let mut rest = records;

        while rest.len() >= Self::RECORD_HEADER && rest[0] == Self::HANDSHAKE_RECORD {
            let length = u16::from_be_bytes([rest[3], rest[4]]) as usize;
            let payload = &rest[Self::RECORD_HEADER..];
            let taken = length.min(payload.len());
            body.extend_from_slice(&payload[..taken]);
            rest = &payload[taken..];
        }

        body
    }

    fn take(data: &[u8], count: usize) -> Option<(&[u8], &[u8])> {
        if data.len() < count {
            return None;
        }
        Some(data.split_at(count))
    }

    fn take_u8_prefixed(data: &[u8]) -> Option<(&[u8], &[u8])> {
        let (length, rest) = Self::take(data, 1)?;
        Self::take(rest, length[0] as usize)
    }

    fn take_u16_prefixed(data: &[u8]) -> Option<(&[u8], &[u8])> {
        let (length, rest) = Self::take(data, 2)?;
        Self::take(rest, u16::from_be_bytes([length[0], length[1]]) as usize)
    }

    // `None` means the bytes ran out or the hello is not a ClientHello.
    fn parse(body: &[u8]) -> Option<bool> {
        let (header, rest) = Self::take(body, Self::HANDSHAKE_HEADER)?;
        if header[0] != Self::CLIENT_HELLO {
            return None;
        }
        let length = u32::from_be_bytes([0, header[1], header[2], header[3]]) as usize;
        let (hello, _) = Self::take(rest, length)?;

        let (_, rest) = Self::take(hello, Self::FIXED_HELLO_PREFIX)?;
        let (_, rest) = Self::take_u8_prefixed(rest)?;
        let (_, rest) = Self::take_u16_prefixed(rest)?;
        let (_, rest) = Self::take_u8_prefixed(rest)?;

        if rest.is_empty() {
            return Some(false);
        }
        let (mut extensions, _) = Self::take_u16_prefixed(rest)?;

        while !extensions.is_empty() {
            let (kind, rest) = Self::take(extensions, 2)?;
            let (data, rest) = Self::take_u16_prefixed(rest)?;
            extensions = rest;

            if u16::from_be_bytes([kind[0], kind[1]]) != Self::SUPPORTED_VERSIONS {
                continue;
            }

            let (versions, _) = Self::take_u8_prefixed(data)?;
            return Some(
                versions
                    .chunks_exact(2)
                    .any(|version| u16::from_be_bytes([version[0], version[1]]) == Self::TLS13),
            );
        }

        Some(false)
    }
}
