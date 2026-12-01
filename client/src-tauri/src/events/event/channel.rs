use common::structs::game::Game;
use serde::{Deserialize, Serialize};
use tauri::Listener;
use tauri_plugin_curia::curia;

pub(crate) const CHANNEL_EVENT: &str = "channel_event";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ChannelEventPayload {
    // One of "create", "delete", "join" or "leave"
    pub event_type: String,
    pub channel_id: String,
    pub channel_name: Option<String>,
    pub creator: Option<String>,
    pub player_name: String,
    pub timestamp: Option<i64>,
    #[serde(default)]
    pub game: Option<Game>,
}

impl ChannelEventPayload {
    pub fn new(
        event_type: String,
        channel_id: String,
        channel_name: Option<String>,
        creator: Option<String>,
        player_name: String,
        timestamp: Option<i64>,
        game: Option<Game>,
    ) -> Self {
        Self {
            event_type,
            channel_id,
            channel_name,
            creator,
            player_name,
            timestamp,
            game,
        }
    }

    #[allow(unused)]
    pub fn register(app: &tauri::App) {
        app.listen(CHANNEL_EVENT, |event| {
            if let Ok(payload) = serde_json::from_str::<ChannelEventPayload>(&event.payload()) {
                curia::info!("channel event", {
                    player: payload.player_name,
                    game: payload.game,
                    event_type: payload.event_type,
                    channel_id: payload.channel_id,
                });
            }
        });
    }
}
