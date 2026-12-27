//! Error types for the common crate

pub mod admission_error;
pub mod chat;
pub mod communication;
pub mod crypto_error;
pub mod discord_link_error;
pub mod endpoint_error;
#[cfg(feature = "net")]
pub mod mod_client_error;
pub mod pairing;
pub mod peer_wire;
pub mod play_zone_error;
pub mod protect_refusal;
pub mod protected_group_error;
pub mod sframe_error;
pub mod update_check_error;

pub use admission_error::AdmissionError;
pub use chat::ChatRejection;
pub use communication::{
    CommunicationError, GameError, GenericCommunicationError, MinecraftCommunicationError,
};
pub use crypto_error::CryptoError;
pub use discord_link_error::DiscordLinkError;
pub use endpoint_error::EndpointError;
#[cfg(feature = "net")]
pub use mod_client_error::ModClientError;
pub use pairing::PairingCodeError;
pub use peer_wire::PeerWireError;
pub use play_zone_error::PlayZoneError;
pub use protect_refusal::ProtectRefusal;
pub use protected_group_error::ProtectedGroupError;
pub use sframe_error::SframeError;
pub use update_check_error::UpdateCheckError;
