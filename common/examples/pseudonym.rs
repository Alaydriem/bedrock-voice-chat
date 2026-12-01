//! Operator lookup: `mise run pseudonym player <gamertag>` or `mise run pseudonym server <address>`.
//! Reads `BVC_PSEUDONYM_KEY` from the environment when set, else uses the key baked into this build.
use common::structs::game::Game;
use common::telemetry::{Pseudonym, ServerKind};

struct PseudonymLookup;

impl PseudonymLookup {
    fn run(args: &[String]) -> Result<String, String> {
        let (kind, value) = match args {
            [_, kind, value, ..] => (kind.as_str(), value.as_str()),
            _ => return Err("usage: pseudonym <player|server> <value>".to_string()),
        };

        let pseudonym = match std::env::var("BVC_PSEUDONYM_KEY") {
            Ok(key) if !key.is_empty() => Pseudonym::new(key.as_bytes(), "prod"),
            _ => Pseudonym::baked(),
        };

        match kind {
            "player" => Ok(format!(
                "ref={} kind=- key={}",
                pseudonym.player(&Game::Minecraft, value),
                pseudonym.key_id()
            )),
            "server" => Ok(format!(
                "ref={} kind={} key={}",
                pseudonym.server(value),
                ServerKind::of(value).as_str(),
                pseudonym.key_id()
            )),
            other => Err(format!("unknown kind `{other}`: use player or server")),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match PseudonymLookup::run(&args) {
        Ok(line) => println!("{line}"),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    }
}
