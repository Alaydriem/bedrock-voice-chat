use std::sync::Arc;

use bvc_server_lib::runtime::ca_store::LegacyCa;
use bvc_server_lib::services::{CaRotationService, CertificateService};
use entity::player;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use sea_orm::{ActiveModelTrait, ActiveValue};
use tempfile::TempDir;
use time::OffsetDateTime;

use super::{BridgePlayer, DatabaseFixture, LegacyAuthority};

/// A deployment that holds the P-256 legacy authority and boots `CaRotationService` over it,
/// or one that never held it.
pub struct CaBridgeFixture {
    pub db: DatabaseFixture,
    pub dir: TempDir,
    pub rotation: Arc<CaRotationService>,
    pub t0: OffsetDateTime,
    pub legacy_pem: String,
    legacy_key_pem: String,
}

impl CaBridgeFixture {
    pub fn sans() -> Vec<String> {
        vec!["localhost".to_string(), "127.0.0.1".to_string()]
    }

    /// Legacy files on disk, then the first boot at `t0`.
    pub async fn upgraded() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let t0 = OffsetDateTime::now_utc();
        let (legacy_pem, legacy_key_pem) = LegacyAuthority::write_at(dir.path(), &Self::sans(), t0);
        Self::boot_first(dir, t0, legacy_pem, legacy_key_pem).await
    }

    /// No legacy files: a fresh install booted at `t0`.
    pub async fn fresh() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        Self::boot_first(dir, OffsetDateTime::now_utc(), String::new(), String::new()).await
    }

    async fn boot_first(
        dir: TempDir,
        t0: OffsetDateTime,
        legacy_pem: String,
        legacy_key_pem: String,
    ) -> Self {
        let db = DatabaseFixture::create().await.expect("database");
        let rotation = Self::boot(&db, &dir, &Self::sans(), t0)
            .await
            .expect("the first boot");
        Self {
            db,
            dir,
            rotation,
            t0,
            legacy_pem,
            legacy_key_pem,
        }
    }

    async fn boot(
        db: &DatabaseFixture,
        dir: &TempDir,
        sans: &[String],
        now: OffsetDateTime,
    ) -> anyhow::Result<Arc<CaRotationService>> {
        CaRotationService::new_shared(
            Arc::new(db.connection.clone()),
            dir.path().to_str().expect("utf-8 path").to_string(),
            sans.to_vec(),
            now,
        )
        .await
    }

    /// Another boot over the same database and directory.
    pub async fn reboot(
        &self,
        sans: &[String],
        now: OffsetDateTime,
    ) -> anyhow::Result<Arc<CaRotationService>> {
        Self::boot(&self.db, &self.dir, sans, now).await
    }

    pub fn certs_path(&self) -> &str {
        self.dir.path().to_str().expect("utf-8 path")
    }

    pub fn legacy_der(&self) -> CertificateDer<'static> {
        CertificateDer::from_pem_slice(self.legacy_pem.as_bytes()).expect("the legacy certificate")
    }

    pub fn root_der(&self) -> CertificateDer<'static> {
        CertificateDer::from_pem_slice(self.rotation.material().root_pem().as_bytes())
            .expect("the root certificate")
    }

    /// A player certificate issued by the P-256 legacy authority, as every player held before
    /// the upgrade.
    pub fn legacy_player(&self, name: &str) -> BridgePlayer {
        let legacy = LegacyCa::new(self.legacy_pem.clone(), self.legacy_key_pem.clone())
            .expect("the legacy authority");
        let mut params =
            rcgen::CertificateParams::new(vec!["localhost".to_string()]).expect("params");
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, format!("minecraft:{name}"));
        params.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
        ];
        let key = rcgen::KeyPair::generate().expect("key");
        let certificate = params
            .signed_by(&key, &legacy.issuer().expect("issuer"))
            .expect("certificate");
        BridgePlayer::new(name, certificate.pem(), key.serialize_pem())
    }

    /// A player certificate issued by the ML-DSA-87 root.
    pub fn root_player(&self, name: &str) -> BridgePlayer {
        let service = CertificateService::new(self.certs_path()).expect("certificate service");
        let (certificate, key) = service
            .sign_player_cert(name, &common::Game::Minecraft)
            .expect("player certificate");
        BridgePlayer::new(name, certificate.pem(), key.serialize_pem())
    }

    pub async fn insert_player(&self, name: &str) {
        let now = chrono::Utc::now().timestamp();
        player::ActiveModel {
            id: ActiveValue::NotSet,
            gamertag: ActiveValue::Set(Some(name.to_string())),
            gamerpic: ActiveValue::Set(None),
            certificate: ActiveValue::Set(String::new()),
            certificate_key: ActiveValue::Set(String::new()),
            banished: ActiveValue::Set(false),
            created_at: ActiveValue::Set(now),
            updated_at: ActiveValue::Set(now),
            game: ActiveValue::Set(common::Game::Minecraft),
        }
        .insert(&self.db.connection)
        .await
        .expect("insert player");
    }
}
