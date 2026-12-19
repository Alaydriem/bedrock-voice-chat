use super::PlayTsigKeyId;

/// A request whose TSIG signature verified: its MAC, which the response signs against, and
/// the key that verified it, which the response is signed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayTsigSigned {
    pub mac: Vec<u8>,
    pub key: PlayTsigKeyId,
}
