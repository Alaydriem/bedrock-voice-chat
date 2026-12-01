use common::structs::game::Game;
use serde::{Deserialize, Serialize};
use tauri::Listener;
use tauri_plugin_curia::curia;

pub(crate) const PLAYER_PRESENCE: &str = "player_presence";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Presence {
    pub player: String,
    pub status: String,
    pub game: Option<Game>,
}

impl Presence {
    pub fn new(player: String, status: String, game: Option<Game>) -> Self {
        Self {
            player,
            status,
            game,
        }
    }

    #[allow(unused)]
    pub fn register(app: &tauri::App) {
        app.listen(PLAYER_PRESENCE, |event| {
            if let Ok(payload) = serde_json::from_str::<Presence>(&event.payload()) {
                curia::info!("player presence changed", {
                    player: payload.player,
                    game: payload.game,
                    status: payload.status,
                });
            }
        });
    }
}
