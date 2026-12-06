use std::time::Duration;

use sea_orm::{ConnectOptions, DatabaseConnection, DbErr};
use tracing::log::LevelFilter;

use super::{AppDbConfig, AppDbFairing};

/// The application database connection Rocket manages.
#[derive(Debug, Clone)]
pub struct AppDb {
    pub conn: DatabaseConnection,
}

impl AppDb {
    pub async fn connect(config: &AppDbConfig) -> Result<AppDb, DbErr> {
        let mut options: ConnectOptions = config.url.clone().into();
        options
            .max_connections(config.max_connections)
            .min_connections(config.min_connections.unwrap_or_default())
            .connect_timeout(Duration::from_secs(config.connect_timeout))
            .sqlx_logging_level(LevelFilter::Debug);

        if let Some(idle_timeout) = config.idle_timeout {
            options.idle_timeout(Duration::from_secs(idle_timeout));
        }

        let conn = sea_orm::Database::connect(options).await?;
        Ok(AppDb { conn })
    }

    pub fn conn(&self) -> &DatabaseConnection {
        &self.conn
    }

    pub fn init() -> AppDbFairing {
        AppDbFairing::new()
    }

    pub fn fetch<P: rocket::Phase>(rocket: &rocket::Rocket<P>) -> Option<&AppDb> {
        rocket.state::<AppDb>()
    }
}
