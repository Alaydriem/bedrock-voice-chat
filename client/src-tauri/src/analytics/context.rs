use crate::analytics::PlayerIdentity;
use common::Game;
use common::telemetry::{Pseudonym, ServerKind};
use parking_lot::RwLock;
use std::sync::Arc;

pub struct AnalyticsContext {
    pseudonym: Arc<Pseudonym>,
    session_id: String,
    server: RwLock<Option<String>>,
    player: RwLock<Option<PlayerIdentity>>,
}

impl AnalyticsContext {
    pub fn new(pseudonym: Arc<Pseudonym>) -> Self {
        Self {
            pseudonym,
            session_id: uuid::Uuid::new_v4().to_string(),
            server: RwLock::new(None),
            player: RwLock::new(None),
        }
    }

    pub fn new_shared(pseudonym: Arc<Pseudonym>) -> Arc<Self> {
        Arc::new(Self::new(pseudonym))
    }

    pub fn set_server(&self, server: Option<String>) {
        *self.server.write() = server;
    }

    pub fn set_player(&self, game: &Game, gamertag: &str) {
        *self.player.write() = Some(PlayerIdentity::new(game, gamertag, &self.pseudonym));
    }

    pub fn clear_player(&self) {
        *self.player.write() = None;
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    // The raw server string. Local state only; telemetry reads the reference and kind.
    pub fn connected_server(&self) -> Option<String> {
        self.server.read().clone()
    }

    pub fn server_ref(&self) -> Option<String> {
        self.server.read().as_deref().map(|s| self.pseudonym.server(s))
    }

    pub fn server_kind(&self) -> Option<&'static str> {
        self.server.read().as_deref().map(|s| ServerKind::of(s).as_str())
    }

    pub fn player_ref(&self) -> Option<String> {
        self.player.read().as_ref().map(|p| p.reference().to_string())
    }

    pub fn key_id(&self) -> &'static str {
        self.pseudonym.key_id()
    }
}
