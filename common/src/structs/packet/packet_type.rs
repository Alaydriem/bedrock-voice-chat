use serde::{Deserialize, Serialize};

/// Postcard encodes a variant as its **index**, so this list is a wire format. Adding a
/// variant anywhere but the end shifts every later discriminant and silently mis-decodes
/// every packet after it — append only.
#[derive(Debug, Clone, Deserialize, Serialize, Eq, PartialEq)]
pub enum PacketType {
    AudioFrame,
    PlayerData,
    PlayerPosition,
    ChannelEvent,
    ChatMessage,
    ChatSend,
    Collection,
    Debug,
    PlayerPresence,
    ServerError,
    HealthCheck,
    BedrockEvent,
    ClientAction,
    QueryState,
    PlayerPreference,
    ChatRejected,
}

impl PacketType {
    /// The minor of the current protocol major that added this packet type. A client
    /// never sends a type to a server whose minor is below it.
    ///
    /// No `_` arm, so a new variant does not compile until it names its minor. A major bump
    /// resets every variant to 0.
    pub fn minor_introduced(&self) -> u32 {
        match self {
            Self::AudioFrame
            | Self::PlayerData
            | Self::PlayerPosition
            | Self::ChannelEvent
            | Self::ChatMessage
            | Self::ChatSend
            | Self::Collection
            | Self::Debug
            | Self::PlayerPresence
            | Self::ServerError
            | Self::HealthCheck
            | Self::BedrockEvent
            | Self::ClientAction
            | Self::QueryState
            | Self::PlayerPreference
            | Self::ChatRejected => 0,
        }
    }
}
