use common::Game;
use common::telemetry::Pseudonym;

#[derive(Debug, Clone)]
pub struct PlayerIdentity {
    reference: String,
}

impl PlayerIdentity {
    pub fn new(game: &Game, gamertag: &str, pseudonym: &Pseudonym) -> Self {
        Self {
            reference: pseudonym.player(game, gamertag),
        }
    }

    pub fn reference(&self) -> &str {
        &self.reference
    }
}
