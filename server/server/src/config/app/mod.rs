mod audio;
mod database;
mod logger;
mod permissions;
pub mod server;
mod tls_key_file;
mod voice;

pub use audio::Audio;
pub use database::Database;
pub use logger::Logger;
pub use permissions::Permissions;
pub use server::Acme;
pub use server::Cors;
pub use server::AcmeProviderKind;
pub use server::BedrockConfig;
pub use server::BedrockServerEntry;
pub use server::Features;
pub use server::Meridian;
pub use server::Minecraft;
pub use server::Enrollment;
pub use server::PeerConfig;
pub use server::PlayTls;
pub use server::Registry;
pub use server::Server;
pub use server::Tls;
pub use tls_key_file::TlsKeyFile;
pub use voice::Voice;
pub use voice::VoiceLimits;

use common::curia;
use rocket::{
    data::{Limits, ToByteUnit},
    figment::Figment,
};

use anyhow::anyhow;
use sea_orm::{ConnectOptions, DatabaseConnection};
use std::net::SocketAddr;
use serde::{Deserialize, Serialize};

/// Application Configuration as described in homemaker.hcl configuration file
#[derive(Serialize, Deserialize, Debug, Clone, schemars::JsonSchema)]
pub struct ApplicationConfig {
    #[serde(default)]
    pub database: Database,
    pub server: Server,
    #[serde(default)]
    pub log: Logger,
    #[serde(default)]
    pub voice: Voice,
    #[serde(default)]
    pub audio: Audio,
    #[serde(default)]
    pub permissions: Permissions,
}

impl Default for ApplicationConfig {
    fn default() -> Self {
        ApplicationConfig {
            database: Database::default(),
            server: Server::default(),
            voice: Voice::default(),
            log: Logger::default(),
            audio: Audio::default(),
            permissions: Permissions::default(),
        }
    }
}

impl ApplicationConfig {
    /// Parses an HCL document into an ApplicationConfig, evaluating
    /// `${env.VAR}` expressions against the provided variable map. A
    /// referenced-but-unset variable is a hard error — never a silent
    /// empty string.
    pub fn from_hcl_str_with_env(
        content: &str,
        env: &std::collections::HashMap<String, String>,
    ) -> Result<Self, anyhow::Error> {
        let mut ctx = hcl::eval::Context::new();
        let env_object: hcl::Map<String, hcl::Value> = env
            .iter()
            .map(|(k, v)| (k.clone(), hcl::Value::String(v.clone())))
            .collect();
        ctx.declare_var("env", hcl::Value::Object(env_object));

        let value: serde_json::Value = hcl::eval::from_str(content, &ctx)
            .map_err(|e| anyhow!("parsing configuration: {e}"))?;
        serde_json::from_value(value).map_err(|e| anyhow!("invalid configuration: {e}"))
    }

    /// Parses an HCL document, exposing the full process environment as the
    /// `env` object so any `${env.VAR}` reference resolves.
    pub fn from_hcl_str(content: &str) -> Result<Self, anyhow::Error> {
        Self::from_hcl_str_with_env(content, &std::env::vars().collect())
    }

    /// Parses the JSON an embedder supplies and applies environment overrides
    /// with the same precedence the CLI uses: env > config > serde default.
    /// The variable map is a parameter so callers can be tested without
    /// mutating process-global environment state.
    pub fn from_json_with_env(
        json: &str,
        vars: std::collections::HashMap<String, String>,
    ) -> Result<Self, anyhow::Error> {
        let config: Self =
            serde_json::from_str(json).map_err(|e| anyhow!("invalid configuration: {e}"))?;
        crate::config::EnvOverrides::from_vars(vars).apply(config)
    }

    /// Returns the database DSN string from the configuration.
    pub fn get_dsn(&self) -> String {
        self.database.get_dsn()
    }

    /// Returns the appropriate log level for Rocket.rs
    pub fn get_rocket_log_level(&self) -> &'static str {
        match self.log.level.as_str() {
            "trace" => "trace",
            "debug" => "info",
            "info" | "warn" | "error" => "warn",
            _ => "off",
        }
    }

    /// The level every sink is admitted at, and the global floor of the default
    /// directive string.
    pub fn get_log_level(&self) -> curia::Level {
        match self.log.level.as_str() {
            "info" => curia::Level::Info,
            "trace" => curia::Level::Trace,
            "debug" => curia::Level::Debug,
            "warn" => curia::Level::Warn,
            _ => curia::Level::Error,
        }
    }

    /// The Rocket configuration, bound where `bind` says rather than where `server.port`
    /// does.
    ///
    /// The public port belongs to the TLS demultiplexer, which relays to this listener on
    /// loopback. `server.port` therefore names what a client dials, never what Rocket
    /// binds, and the two are no longer the same thing.
    pub fn get_rocket_config(&self, bind: SocketAddr) -> Result<Figment, anyhow::Error> {
        let cert_path = std::path::Path::new(&self.server.tls.certificate);
        let key_path = std::path::Path::new(&self.server.tls.key);

        if !cert_path.exists() {
            return Err(anyhow!(
                "TLS certificate not found at path: {}",
                cert_path.display()
            ));
        }

        if !key_path.exists() {
            return Err(anyhow!(
                "TLS private key not found at path: {}",
                key_path.display()
            ));
        }

        let cert_pem_bytes = std::fs::read(cert_path).map_err(|e| {
            anyhow!(
                "reading TLS certificate at path {}: {}",
                cert_path.display(),
                e
            )
        })?;
        let key_pem = TlsKeyFile::single_key_pem(key_path)?;

        let tls = rocket::tls::TlsConfig::from_bytes(&cert_pem_bytes, key_pem.as_bytes())
            .with_mutual(
                rocket::mtls::MtlsConfig::from_path(format!(
                    "{}/ca.crt",
                    &self.server.tls.certs_path
                ))
                .mandatory(false),
            );

        let figment = self.get_plain_rocket_config(bind)?.merge(("tls", tls));

        Ok(figment)
    }

    /// The Rocket configuration for the BDS listener: the plain figment plus a certificate
    /// and key, and no client certificate verification.
    pub fn get_bds_rocket_config(&self, bind: SocketAddr) -> Result<Figment, anyhow::Error> {
        let cert_path = std::path::Path::new(&self.server.tls.certificate);
        let key_path = std::path::Path::new(&self.server.tls.key);

        if !cert_path.exists() {
            return Err(anyhow!(
                "TLS certificate not found at path: {}",
                cert_path.display()
            ));
        }

        if !key_path.exists() {
            return Err(anyhow!(
                "TLS private key not found at path: {}",
                key_path.display()
            ));
        }

        let cert_pem_bytes = std::fs::read(cert_path).map_err(|e| {
            anyhow!(
                "reading TLS certificate at path {}: {}",
                cert_path.display(),
                e
            )
        })?;
        let key_pem = TlsKeyFile::single_key_pem(key_path)?;

        let tls = rocket::tls::TlsConfig::from_bytes(&cert_pem_bytes, key_pem.as_bytes());

        Ok(self.get_plain_rocket_config(bind)?.merge(("tls", tls)))
    }

    /// The Rocket configuration for a listener that speaks plain HTTP.
    ///
    /// The same figment as `get_rocket_config` without any `tls.*` key and without the
    /// certificate file checks, so it works on a server that has no certificate yet. This is
    /// the listener the mods on this machine reach through the demultiplexer.
    pub fn get_plain_rocket_config(&self, bind: SocketAddr) -> Result<Figment, anyhow::Error> {
        self.database.validate()?;
        curia::info!("Database: {}", self.database.get_redacted_dsn());
        let figment = rocket::Config::figment()
            .merge(("cli_colors", false))
            .merge(("profile", rocket::figment::Profile::new("release")))
            .merge(("ident", false))
            .merge(("log_level", self.get_rocket_log_level()))
            .merge(("port", bind.port()))
            .merge(("address", bind.ip().to_string()))
            .merge(("limits", Limits::new().limit("json", (10).megabytes())))
            .merge(("shutdown.ctrlc", false))
            .merge((
                "minecraft.access_token",
                &self.server.minecraft.access_token,
            ))
            .merge((
                "databases.app",
                crate::http::pool::AppDbConfig {
                    url: self.get_dsn().to_string(),
                    min_connections: None,
                    max_connections: 1024,
                    connect_timeout: 3,
                    idle_timeout: Some(1),
                    sqlx_logging: false,
                },
            ));

        Ok(figment)
    }

    /// Create a standalone database connection for CLI commands.
    pub async fn create_database_connection(&self) -> Result<DatabaseConnection, anyhow::Error> {
        self.database.validate()?;
        let dsn = self.database.get_dsn();

        let mut options = ConnectOptions::new(dsn);
        options
            .max_connections(10)
            .min_connections(1)
            .connect_timeout(std::time::Duration::from_secs(3))
            .idle_timeout(std::time::Duration::from_secs(60))
            .sqlx_logging(false);

        let conn = sea_orm::Database::connect(options).await?;
        Ok(conn)
    }
}
