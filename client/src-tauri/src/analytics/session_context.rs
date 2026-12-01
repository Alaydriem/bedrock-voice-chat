use std::sync::Arc;

use common::structs::game::Game;
use common::structs::telemetry::SessionRefs;
use common::telemetry::{Pseudonym, ServerKind};
use parking_lot::RwLock;

/// The session context every telemetry event carries, readable from any thread. Sentry scope
/// tags are per-thread, so values set on one thread never reach the `sentry-sink` thread or a
/// panicking thread; the enricher reads this instead.
pub struct SessionContext {
    pseudonym: Arc<Pseudonym>,
    refs: RwLock<SessionRefs>,
}

impl SessionContext {
    pub fn new(pseudonym: Arc<Pseudonym>) -> Self {
        Self {
            pseudonym,
            refs: RwLock::new(SessionRefs {
                session_id: uuid::Uuid::new_v4().to_string(),
                player_ref: None,
                server_ref: None,
                server_kind: None,
            }),
        }
    }

    pub fn new_shared(pseudonym: Arc<Pseudonym>) -> Arc<Self> {
        Arc::new(Self::new(pseudonym))
    }

    // One value per launch. The JSON log, Sentry and PostHog carry the same one, so the three
    // can be correlated during triage.
    pub fn session_id(&self) -> String {
        self.refs.read().session_id.clone()
    }

    pub fn set_server(&self, address: Option<&str>) {
        let (reference, kind) = match address {
            Some(address) => (Some(self.pseudonym.server(address)), Some(ServerKind::of(address))),
            None => (None, None),
        };
        let mut refs = self.refs.write();
        refs.server_ref = reference;
        refs.server_kind = kind;
    }

    // A player reference exists only when the game is known.
    pub fn set_player(&self, game: Option<&Game>, name: Option<&str>) {
        let reference = game.zip(name).map(|(game, name)| self.pseudonym.player(game, name));
        self.refs.write().player_ref = reference;
    }

    pub fn refs(&self) -> SessionRefs {
        self.refs.read().clone()
    }

    pub fn key_id(&self) -> &'static str {
        self.pseudonym.key_id()
    }

    pub fn pseudonym(&self) -> &Arc<Pseudonym> {
        &self.pseudonym
    }
}
