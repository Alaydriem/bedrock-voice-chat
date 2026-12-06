use common::curia;
use rocket::fairing::{Fairing, Info, Kind};
use rocket::{Build, Rocket};

use super::{AppDb, AppDbConfig};

/// Connects the application database during ignite and hands it to Rocket as managed state.
pub struct AppDbFairing;

impl AppDbFairing {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AppDbFairing {
    fn default() -> Self {
        Self::new()
    }
}

#[rocket::async_trait]
impl Fairing for AppDbFairing {
    fn info(&self) -> Info {
        Info {
            name: "Application database",
            kind: Kind::Ignite,
        }
    }

    async fn on_ignite(&self, rocket: Rocket<Build>) -> rocket::fairing::Result {
        let config = match rocket.figment().extract_inner::<AppDbConfig>("databases.app") {
            Ok(config) => config,
            Err(e) => {
                curia::error!("database pool could not start", { error: e.to_string() });
                return Err(rocket);
            }
        };

        match AppDb::connect(&config).await {
            Ok(app_db) => Ok(rocket.manage(app_db)),
            Err(e) => {
                curia::error!("database pool could not start", { error: e.to_string() });
                Err(rocket)
            }
        }
    }
}
