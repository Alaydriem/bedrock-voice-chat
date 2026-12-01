#[cfg(feature = "net")]
pub mod ncryptflib;

#[cfg(feature = "net")]
pub mod auth;
pub mod encoding;
pub mod errors;
pub use serde::{Deserialize, Serialize};

pub mod consts;
pub mod game_data;
pub mod logging;
#[cfg(feature = "net")]
pub mod net;
pub mod players;
pub mod request;
pub mod response;
#[cfg(any(feature = "quic", feature = "net"))]
pub mod rustls;
pub mod structs;
pub mod telemetry;
pub mod tls;
pub mod traits;

// Re-export error types
pub use errors::{
    CommunicationError, GameError, GenericCommunicationError, MinecraftCommunicationError,
};

// The one path every BVC crate reaches the logger by. Declared here rather
// than per-crate so the root and server workspaces cannot resolve two of them.
pub use curia;

#[cfg(feature = "net")]
pub use reqwest;

// Re-export s2n-quic when feature is enabled
#[cfg(feature = "quic")]
pub use s2n_quic;
#[cfg(feature = "quic")]
pub use s2n_quic_core;

// Re-export cpal when audio feature is enabled
#[cfg(feature = "audio")]
pub use rodio::cpal;

#[cfg(feature = "bedrock-protocol")]
pub use bedrock_protocol;
#[cfg(feature = "bedrock-server")]
pub use bedrock_server;

// Re-export game types for backward compatibility
pub use structs::game::{Coordinate, Game, GameData, Orientation, Player};

// Re-export important types for easy access
pub use structs::players::{PlayerIdentity, PlayerIdentityError, PlayerSource};
pub use structs::recording::{RecordingPlayerData, SessionManifest};

// Re-export new player system types
pub use game_data::{Dimension, GameDataCollection};
pub use players::{GenericPlayer, MinecraftPlayer, PlayerEnum};
pub use traits::player_data::{PlayerData as PlayerDataTrait, SpatialPlayer};
