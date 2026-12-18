//! A real `RocketManager` running as the BDS listener.
//!
//! Production reaches this listener through the demultiplexer for a hello without TLS 1.3.
//! The tests dial it directly, so what they observe is the TLS configuration, routing and
//! guards of the listener itself.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use bvc_server_lib::config::ApplicationConfig;
use bvc_server_lib::demux::ApiBind;
use bvc_server_lib::http::manager::{RocketListener, RocketManager};
use bvc_server_lib::runtime::ca_cert::CaCertManager;
use bvc_server_lib::runtime::ca_store::LegacyCa;
use bvc_server_lib::services::{
    AccessTokenService, AudioPlaybackService, BedrockEventService, CertificateRevocationService,
    CertificateService, ChatService, CurrentNonce, MetricsService, PlayerIdentityService,
    PlayerRegistrarService,
};
use bvc_server_lib::stream::quic::{CacheManager, WebhookReceiver};
use migration::{Migrator, MigratorTrait};
use sea_orm::{ConnectOptions, Database};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use super::ca::GeneratedCa;
use super::tls_probe::TlsProbe;

pub const BDS_TOKEN: &str = "bds-test-token";

pub struct BdsServer {
    pub ca_pem: String,
    pub token: &'static str,
    pub certificate_path: std::path::PathBuf,
    pub key_path: std::path::PathBuf,
    pub cert_service: Arc<CertificateService>,
    tls_ca: LegacyCa,
    pub manager: Arc<RocketManager>,
    bind: ApiBind,
    task: Option<tokio::task::JoinHandle<()>>,
    _tmp: TempDir,
}

impl BdsServer {
    pub async fn start() -> Result<Self> {
        common::rustls::Tls13Provider::install_default();

        let tmp = TempDir::new()?;
        let certs_path = tmp.path().join("certs");
        std::fs::create_dir_all(&certs_path)?;
        let assets_path = tmp.path().join("assets");
        std::fs::create_dir_all(&assets_path)?;
        let db_path = tmp.path().join("bds.sqlite3");
        std::fs::File::create(&db_path)?;

        let ca = GeneratedCa::generate(&["localhost".into(), "127.0.0.1".into()])?;
        std::fs::write(certs_path.join("ca.crt"), &ca.cert_pem)?;
        std::fs::write(certs_path.join("ca.key"), &ca.key_pem)?;
        let cert_service = CertificateService::new_shared(certs_path.to_str().unwrap())?;

        let tls_key_pem = rcgen::KeyPair::generate()?.serialize_pem();
        let tls_ca_pem = CaCertManager::resign_legacy(
            "",
            &tls_key_pem,
            &["localhost".to_string()],
            time::OffsetDateTime::now_utc(),
        )?
        .ok_or_else(|| anyhow!("an empty certificate was not signed"))?;
        let tls_ca = LegacyCa::new(tls_ca_pem, tls_key_pem)?;

        let certificate_path = certs_path.join("server.crt");
        let key_path = certs_path.join("server.key");
        Self::write_leaf(&tls_ca, &certificate_path, &key_path)?;

        let mut options = ConnectOptions::new(format!("sqlite://{}", db_path.display()));
        options
            .max_connections(8)
            .min_connections(1)
            .connect_timeout(Duration::from_secs(3))
            .idle_timeout(Duration::from_secs(30))
            .sqlx_logging(false);
        let db = Arc::new(Database::connect(options).await?);
        Migrator::up(db.as_ref(), None).await?;

        let mut config = ApplicationConfig::default();
        config.database.scheme = "sqlite".into();
        config.database.database = db_path.to_string_lossy().into_owned();
        config.server.tls.certificate = certificate_path.to_string_lossy().into_owned();
        config.server.tls.key = key_path.to_string_lossy().into_owned();
        config.server.tls.certs_path = certs_path.to_string_lossy().into_owned();
        config.server.assets_path = assets_path.to_string_lossy().into_owned();

        let (webhook_tx, mut webhook_rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move { while webhook_rx.recv().await.is_some() {} });
        let webhook = WebhookReceiver::new(webhook_tx);

        let playback = Arc::new(AudioPlaybackService::new(
            webhook.clone(),
            ".".to_string(),
            CancellationToken::new(),
            1,
        ));
        let bedrock = BedrockEventService::new_shared(
            playback.clone(),
            webhook.clone(),
            db.clone(),
            config.server.bedrock.proxy_event_freshness_threshold_secs,
        );
        let (metrics, _posthog) = MetricsService::new_shared(
            false,
            &ca.cert_pem,
            "",
            Vec::new(),
            false,
            config.voice.recording.enabled,
            None,
            bvc_server_lib::services::HostKind::Standalone,
            false,
        );
        let access_token_service =
            AccessTokenService::new_shared(db.clone(), Some(BDS_TOKEN.to_string()), true);

        let bind = ApiBind::reserve()?;
        let manager = Arc::new(RocketManager::new(
            config,
            RocketListener::Bds,
            bind.clone(),
            webhook,
            CacheManager::new(),
            PlayerRegistrarService::new(db.clone(), cert_service.clone()),
            PlayerIdentityService::new(db.clone()),
            playback,
            bedrock,
            ChatService::new_shared(true),
            cert_service.clone(),
            CertificateRevocationService::new_shared(),
            None,
            metrics,
            bvc_server_lib::runtime::ReadinessState::new_shared(),
            CurrentNonce::new_shared(),
            None,
            access_token_service,
        ));

        let mut server = Self {
            ca_pem: tls_ca.certificate_pem().to_string(),
            tls_ca,
            token: BDS_TOKEN,
            certificate_path,
            key_path,
            cert_service,
            manager,
            bind,
            task: None,
            _tmp: tmp,
        };
        server.launch().await?;

        Ok(server)
    }

    /// Where the listener is bound. Read after each launch, because a restart may re-pick
    /// the port.
    pub fn addr(&self) -> SocketAddr {
        self.bind.addr()
    }

    pub fn base_url(&self) -> String {
        format!("https://{}", self.addr())
    }

    /// A reqwest client that trusts the CA and offers at most TLS 1.2.
    pub fn tls12_client(&self) -> Result<reqwest::Client> {
        Ok(reqwest::Client::builder()
            .use_rustls_tls()
            .https_only(true)
            .add_root_certificate(reqwest::Certificate::from_pem(self.ca_pem.as_bytes())?)
            .max_tls_version(reqwest::tls::Version::TLS_1_2)
            .timeout(Duration::from_secs(5))
            .build()?)
    }

    /// Replaces the certificate and key on disk with a freshly issued pair.
    pub fn renew_certificate(&self) -> Result<()> {
        Self::write_leaf(&self.tls_ca, &self.certificate_path, &self.key_path)
    }

    /// Stops the listener and waits for it to finish.
    pub async fn stop(&mut self) -> Result<()> {
        self.manager.stop().await?;
        if let Some(task) = self.task.take() {
            tokio::time::timeout(Duration::from_secs(20), task)
                .await
                .map_err(|_| anyhow!("the BDS listener did not stop"))??;
        }

        Ok(())
    }

    /// Starts the listener again and waits until it completes a handshake.
    pub async fn launch(&mut self) -> Result<()> {
        let manager = self.manager.clone();
        self.task = Some(tokio::spawn(async move {
            let _ = manager.start().await;
        }));

        for _ in 0..100 {
            if TlsProbe::handshake(self.addr(), "localhost", TlsProbe::tls12_only())
                .await
                .is_ok()
            {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        Err(anyhow!("the BDS listener did not become ready"))
    }

    /// A certificate and key, as one PEM, for a client of the BDS listener's own authority.
    pub fn client_identity(&self) -> Result<String> {
        let (certificate, key) = Self::issue_leaf(&self.tls_ca, "Steve")?;
        Ok(format!("{certificate}\n{key}"))
    }

    // TLS 1.2 has no ML-DSA signature scheme, so the listener's leaf and its authority are P-256.
    fn issue_leaf(tls_ca: &LegacyCa, common_name: &str) -> Result<(String, String)> {
        let mut params = rcgen::CertificateParams::new(vec![
            "localhost".to_string(),
            "127.0.0.1".to_string(),
        ])?;
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, common_name);
        params.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
        ];
        let key = rcgen::KeyPair::generate()?;
        let certificate = params.signed_by(&key, &tls_ca.issuer()?)?;

        Ok((certificate.pem(), key.serialize_pem()))
    }

    fn write_leaf(
        tls_ca: &LegacyCa,
        certificate_path: &std::path::Path,
        key_path: &std::path::Path,
    ) -> Result<()> {
        let (certificate, key) = Self::issue_leaf(tls_ca, "server")?;
        std::fs::write(certificate_path, certificate)?;
        std::fs::write(key_path, key)?;

        Ok(())
    }
}
