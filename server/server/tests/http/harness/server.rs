//! `TestServer` — the entry point each integration test uses.
//!
//! Construction order matters and is stable across tests:
//! 1. TempDir for certs / assets / sqlite db
//! 2. CA generated in TempDir
//! 3. Server TLS leaf signed by CA (so reqwest trusts the server via add_root_certificate)
//! 4. SQLite connected, migrations run
//! 5. Admin player + admin permission inserted
//! 6. Admin's client cert signed (used by `admin_client()`)
//! 7. Rocket spawned on a random port; we poll until reachable

use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use bvc_server_lib::config::ApplicationConfig;
use bvc_server_lib::runtime::ca_store::LegacyCa;
use bvc_server_lib::services::{CaRotationService, CertificateRevocationService, CertificateService};
use common::Game;
use common::structs::permission::PermissionEffect;
use entity::player;
use migration::{Migrator, MigratorTrait};
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, ConnectOptions, Database, DatabaseConnection,
    EntityTrait, QueryFilter,
};
use tempfile::TempDir;

use super::legacy_authority::LegacyAuthority;
use super::fixtures::{PermissionFixture, PlayerFixture};
use super::http_client::MtlsClient;
use super::rocket_harness::RocketHarness;

pub const ADMIN_GAMERTAG: &str = "RootAdmin";
pub const ADMIN_GAME: Game = Game::Minecraft;

pub struct TestServer {
    pub base_url: String,
    pub ca_pem: String,
    pub admin_cert: String,
    pub admin_key: String,
    pub admin_id: i32,
    pub cert_service: Arc<CertificateService>,
    pub revocations: Arc<CertificateRevocationService>,
    pub db: DatabaseConnection,
    pub readiness: Arc<bvc_server_lib::runtime::ReadinessState>,
    pub nonce: Arc<bvc_server_lib::services::CurrentNonce>,
    pub ca_rotation: Arc<CaRotationService>,
    pub booted_at: time::OffsetDateTime,
    // The legacy authority's certificate and key, when the server started bridged.
    legacy: Option<(String, String)>,
    _tmp: TempDir,
    _server_task: tokio::task::JoinHandle<()>,
}

impl TestServer {
    pub async fn start() -> Result<Self> {
        Self::start_with(true, true, 0, true, false).await
    }

    // A deployment upgraded from a P-256 authority: the legacy authority is planted before
    // `CaRotationService` boots, so the bridge is active.
    pub async fn start_bridged() -> Result<Self> {
        Self::start_with(true, true, 0, true, true).await
    }

    pub async fn start_with_recording(recording_enabled: bool) -> Result<Self> {
        Self::start_with(recording_enabled, true, 0, true, false).await
    }

    pub async fn start_with_chat(chat_enabled: bool) -> Result<Self> {
        Self::start_with(true, chat_enabled, 0, true, false).await
    }

    pub async fn start_with_capacity(connections: u32) -> Result<Self> {
        Self::start_with(true, true, connections, true, false).await
    }

    pub async fn start_with_radar(radar_enabled: bool) -> Result<Self> {
        Self::start_with(true, true, 0, radar_enabled, false).await
    }

    // A player whose stored certificate comes from the P-256 legacy authority, as every
    // player held before the upgrade. Only a bridged server has that authority.
    pub async fn legacy_player(&self, gamertag: &str, game: &Game) -> Result<(String, String)> {
        let legacy = self
            .legacy
            .as_ref()
            .ok_or_else(|| anyhow!("this server was not started bridged"))?;
        let authority = LegacyCa::new(legacy.0.clone(), legacy.1.clone())?;
        let mut params = rcgen::CertificateParams::new(vec!["localhost".to_string()])?;
        params.distinguished_name.push(
            rcgen::DnType::CommonName,
            format!("{}:{}", game.as_str(), gamertag),
        );
        params.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
        ];
        let key = rcgen::KeyPair::generate()?;
        let certificate = params.signed_by(&key, &authority.issuer()?)?;
        let (certificate, key) = (certificate.pem(), key.serialize_pem());
        PlayerFixture::insert_with_certificate(
            &self.db,
            gamertag,
            game,
            certificate.clone(),
            key.clone(),
        )
        .await?;
        Ok((certificate, key))
    }

    // Moves the clock to the end of the bridge window and runs the hourly check.
    pub async fn retire(&self) -> Result<()> {
        self.ca_rotation
            .tick(self.booted_at + time::Duration::days(15))
            .await?;
        Ok(())
    }

    pub fn root_pem(&self) -> String {
        self.ca_rotation.material().root_pem().to_string()
    }

    async fn start_with(
        recording_enabled: bool,
        chat_enabled: bool,
        connections: u32,
        radar_enabled: bool,
        bridged: bool,
    ) -> Result<Self> {
        // rustls crypto provider: install once per process; ignore re-install error.
        common::rustls::Tls13Provider::install_default();

        let tmp = TempDir::new()?;
        let certs_path = tmp.path().join("certs");
        std::fs::create_dir_all(&certs_path)?;
        let assets_path = tmp.path().join("assets");
        std::fs::create_dir_all(&assets_path)?;
        let db_path = tmp.path().join("test.sqlite3");
        std::fs::File::create(&db_path)?;

        let port = Self::pick_free_port()?;
        let base_url = format!("https://127.0.0.1:{}", port);

        let dsn = format!("sqlite://{}", db_path.display());
        let mut opts = ConnectOptions::new(dsn);
        opts.max_connections(8)
            .min_connections(1)
            .connect_timeout(Duration::from_secs(3))
            .idle_timeout(Duration::from_secs(30))
            .sqlx_logging(false);
        let db = Database::connect(opts).await?;
        Migrator::up(&db, None).await?;

        let sans = vec!["localhost".to_string(), "127.0.0.1".to_string()];
        let booted_at = time::OffsetDateTime::now_utc();
        let legacy = bridged.then(|| LegacyAuthority::write_at(&certs_path, &sans, booted_at));
        let ca_rotation = CaRotationService::new_shared(
            Arc::new(db.clone()),
            certs_path.to_str().unwrap().to_string(),
            sans,
            booted_at,
        )
        .await?;
        let ca_pem = ca_rotation.material().root_pem().to_string();
        let cert_service = CertificateService::new_shared(certs_path.to_str().unwrap())?;

        // The server presents the chain the rotation service issued, so the test's reqwest
        // client trusts it through the root.
        let (server_cert_path, server_key_path) = ca_rotation.server_certificate_paths();
        let server_cert_path = std::path::PathBuf::from(server_cert_path);
        let server_key_path = std::path::PathBuf::from(server_key_path);

        let admin = PlayerFixture::insert(&db, &cert_service, ADMIN_GAMERTAG, &ADMIN_GAME).await?;
        PermissionFixture::upsert(&db, admin.id, "admin", PermissionEffect::Allow).await?;
        let admin_id = admin.id;

        let (admin_cert_obj, admin_key_obj) =
            cert_service.sign_player_cert(ADMIN_GAMERTAG, &ADMIN_GAME)?;
        let admin_cert = admin_cert_obj.pem();
        let admin_key = admin_key_obj.serialize_pem();

        let mut config = ApplicationConfig::default();
        config.database.scheme = "sqlite".into();
        config.database.database = db_path.to_string_lossy().into_owned();
        config.server.port = port as u32;
        config.server.listen = "127.0.0.1".to_string();
        config.server.tls.certificate = server_cert_path.to_string_lossy().into_owned();
        config.server.tls.key = server_key_path.to_string_lossy().into_owned();
        config.server.tls.certs_path = certs_path.to_string_lossy().into_owned();
        config.server.assets_path = assets_path.to_string_lossy().into_owned();
        config.server.minecraft.access_token = "test-mc-token".to_string();
        config.voice.recording.enabled = recording_enabled;
        config.server.features.chat = chat_enabled;
        config.server.features.radar = radar_enabled;
        config.voice.limits.connections = connections;

        let identity_service =
            bvc_server_lib::services::PlayerIdentityService::new(Arc::new(db.clone()));
        let player_registrar = bvc_server_lib::services::PlayerRegistrarService::new(
            Arc::new(db.clone()),
            cert_service.clone(),
        );
        // The harness never boots QUIC, so the flag starts (and stays) false
        // unless a test raises it explicitly.
        let readiness = bvc_server_lib::runtime::ReadinessState::new_shared();
        let revocations = CertificateRevocationService::new_shared();
        let nonce = bvc_server_lib::services::CurrentNonce::new_shared();
        // Built here rather than in the harness so a test can mint through the same instance
        // Rocket verifies against. The scalar is treated as configured because the harness
        // sets it on the config above, which is what a `BVC_ACCESS_TOKEN` deployment does.
        let access_token_service = bvc_server_lib::services::AccessTokenService::new_shared(
            Arc::new(db.clone()),
            Some(config.server.minecraft.access_token.clone()),
            true,
        );
        let server_task = RocketHarness::launch(
            config,
            cert_service.clone(),
            identity_service,
            player_registrar,
            readiness.clone(),
            revocations.clone(),
            nonce.clone(),
            access_token_service.clone(),
            ca_rotation.clone(),
        )
        .await?;

        // Poll until the server accepts connections (the introspect probe expects 401
        // because the probe client has no client cert; we treat any HTTP response as ready).
        let probe = MtlsClient::no_identity(&ca_pem)?;
        let probe_url = format!("{}/api/auth/introspect", base_url);
        Self::wait_for_ready(&probe, &probe_url).await?;

        Ok(TestServer {
            base_url,
            ca_pem,
            admin_cert,
            admin_key,
            admin_id,
            cert_service,
            revocations,
            db,
            readiness,
            nonce,
            ca_rotation,
            booted_at,
            legacy,
            _tmp: tmp,
            _server_task: server_task,
        })
    }

    /// Revokes a certificate by its PEM, the way banning does.
    ///
    /// Writes through the same service instance Rocket holds, so the running server's cache
    /// is invalidated rather than left holding a stale negative.
    pub async fn revoke_certificate(&self, cert_pem: &str) -> Result<()> {
        self.revocations
            .revoke_pem(&self.db, cert_pem, None, "test")
            .await?;
        Ok(())
    }

    pub fn admin_client(&self) -> Result<reqwest::Client> {
        MtlsClient::with_identity(&self.ca_pem, &self.admin_cert, &self.admin_key)
    }

    // An mTLS client presenting an arbitrary CA-signed identity (e.g. an
    // `issue_player` cert), for routes guarded by `Certificate<'_>`.
    pub fn mtls_client(&self, cert_pem: &str, key_pem: &str) -> Result<reqwest::Client> {
        MtlsClient::with_identity(&self.ca_pem, cert_pem, key_pem)
    }

    pub fn noauth_client(&self) -> Result<reqwest::Client> {
        MtlsClient::no_identity(&self.ca_pem)
    }

    /// Returns the certificate the player row actually holds.
    ///
    /// This used to sign a second, different certificate and hand that to the caller, so a
    /// test client authenticated with a credential the server had no record of — matching
    /// only by Common Name. Anything keyed on the certificate itself, such as revocation,
    /// then had nothing to bite on.
    pub async fn issue_player(&self, gamertag: &str, game: &Game) -> Result<(String, String)> {
        let player = PlayerFixture::insert(&self.db, &self.cert_service, gamertag, game).await?;
        Ok((player.certificate, player.certificate_key))
    }

    // Issues a player AND grants it `permission` (Allow), returning its mTLS
    // (cert, key) PEMs. For routes gated on a specific permission.
    pub async fn issue_player_with_perm(
        &self,
        gamertag: &str,
        game: &Game,
        permission: &str,
    ) -> Result<(String, String)> {
        let player = PlayerFixture::insert(&self.db, &self.cert_service, gamertag, game).await?;
        PermissionFixture::upsert(&self.db, player.id, permission, PermissionEffect::Allow).await?;
        Ok((player.certificate, player.certificate_key))
    }

    pub async fn mark_banished(&self, gamertag: &str, game: &Game, banished: bool) -> Result<()> {
        let p = player::Entity::find()
            .filter(player::Column::Gamertag.eq(gamertag))
            .filter(player::Column::Game.eq(game.clone()))
            .one(&self.db)
            .await?
            .ok_or_else(|| anyhow!("player {} not found", gamertag))?;
        let mut active: player::ActiveModel = p.into();
        active.banished = ActiveValue::Set(banished);
        active.update(&self.db).await?;
        Ok(())
    }

    // Reserved and released, because Rocket binds its own socket and cannot be handed a
    // listener. That leaves a window in which another test in this process wins the same
    // ephemeral port, and the loser's Rocket then fails to bind with an error the test
    // reports as "server did not become ready" — a port race wearing a readiness failure's
    // clothes. A held set makes the window one per port instead of one per attempt.
    fn pick_free_port() -> Result<u16> {
        static TAKEN: std::sync::Mutex<Option<std::collections::HashSet<u16>>> =
            std::sync::Mutex::new(None);

        for _ in 0..64 {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let port = listener.local_addr()?.port();
            drop(listener);

            let mut guard = TAKEN.lock().expect("port reservation lock");
            let taken = guard.get_or_insert_with(std::collections::HashSet::new);
            if taken.insert(port) {
                return Ok(port);
            }
        }

        Err(anyhow!("could not reserve a free port for the test server"))
    }

    async fn wait_for_ready(client: &reqwest::Client, url: &str) -> Result<()> {
        for _ in 0..50 {
            match client.get(url).send().await {
                Ok(_) => return Ok(()),
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
        Err(anyhow!("server did not become ready within timeout"))
    }
}
