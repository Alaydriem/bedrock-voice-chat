use common::structs::game::Game;

/// The client's reading of a `game` tag. Bedrock is Minecraft here: a player reference is keyed
/// on the game, and both editions share one gamertag namespace on the client.
pub struct GameTag;

impl GameTag {
    pub fn parse(tag: &str) -> Option<Game> {
        match tag {
            "minecraft" | "bedrock" => Some(Game::Minecraft),
            _ => None,
        }
    }
}
