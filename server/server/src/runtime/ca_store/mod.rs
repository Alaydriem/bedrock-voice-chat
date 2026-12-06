//! Database-backed storage for the deployment's certificate authorities.
//!
//! The database is the source of truth. The root is written to `certs_path` on every boot
//! because `CertificateService` and the TLS stacks take file paths. `certs_path` can be a
//! temp directory: a container needs no persistent volume.

use anyhow::{Result, anyhow};
use common::curia;
use entity::certificate_authority;
use sea_orm::{ActiveValue, ConnectionTrait, EntityTrait, PaginatorTrait};
use std::fs;
use std::path::Path;

mod disk_material;
mod generation;
mod legacy_ca;
mod root_ca;

pub use disk_material::CaDiskMaterial;
pub use generation::CaGeneration;
pub use legacy_ca::LegacyCa;
pub use root_ca::RootCa;

use super::ca_cert::{CaCertManager, RootCertificate};
use time::OffsetDateTime;

pub struct CaStore;

impl CaStore {
    /// Whether the database already holds a certificate authority.
    pub async fn exists<C: ConnectionTrait>(conn: &C) -> Result<bool> {
        Ok(certificate_authority::Entity::find().count(conn).await? > 0)
    }

    /// Imports `ca.crt` and `ca.key` from `certs_path` as row 1, only when the table is empty
    /// and the key is a P-256 key. A certificate that is missing or was not issued by the key
    /// is signed again with that key. Returns whether a row was imported.
    pub async fn import_legacy_from_disk<C: ConnectionTrait>(
        conn: &C,
        certs_path: &str,
        now: OffsetDateTime,
    ) -> Result<bool> {
        if Self::exists(conn).await? {
            return Ok(false);
        }
        let dir = Path::new(certs_path);
        let Ok(key_pem) = fs::read_to_string(dir.join("ca.key")) else {
            return Ok(false);
        };
        let Ok(keypair) = rcgen::KeyPair::from_pem(&key_pem) else {
            return Ok(false);
        };
        if keypair.algorithm() != &rcgen::PKCS_ECDSA_P256_SHA256 {
            return Ok(false);
        }

        let existing = fs::read_to_string(dir.join("ca.crt")).unwrap_or_default();
        let certificate_pem = match CaCertManager::resign_legacy(&existing, &key_pem, &[], now)? {
            Some(signed) => signed,
            None => existing,
        };
        LegacyCa::new(certificate_pem.clone(), key_pem.clone())?;

        let stamp = now.unix_timestamp();
        let model = certificate_authority::ActiveModel {
            id: ActiveValue::Set(CaGeneration::Legacy.row_id()),
            certificate_pem: ActiveValue::Set(certificate_pem),
            key_pem: ActiveValue::Set(Some(key_pem)),
            algorithm: ActiveValue::Set(CaGeneration::Legacy.algorithm().to_string()),
            retired_at: ActiveValue::Set(None),
            created_at: ActiveValue::Set(stamp),
            updated_at: ActiveValue::Set(stamp),
        };
        certificate_authority::Entity::insert(model)
            .exec(conn)
            .await
            .map_err(|e| anyhow!("importing the legacy certificate authority: {e}"))?;
        curia::info!("Imported the on-disk certificate authority as the legacy authority.");
        Ok(true)
    }

    /// The legacy authority, while it is not retired and still holds its key.
    pub async fn active_legacy<C: ConnectionTrait>(conn: &C) -> Result<Option<LegacyCa>> {
        let Some(row) = certificate_authority::Entity::find_by_id(CaGeneration::Legacy.row_id())
            .one(conn)
            .await?
        else {
            return Ok(None);
        };
        if row.retired_at.is_some() {
            return Ok(None);
        }
        match row.key_pem {
            Some(key) => Ok(Some(LegacyCa::new(row.certificate_pem, key)?)),
            None => Ok(None),
        }
    }

    /// Replaces the certificate of row 1. The key is untouched.
    pub async fn update_legacy_certificate<C: ConnectionTrait>(
        conn: &C,
        certificate_pem: &str,
        now: OffsetDateTime,
    ) -> Result<()> {
        let model = certificate_authority::ActiveModel {
            id: ActiveValue::Unchanged(CaGeneration::Legacy.row_id()),
            certificate_pem: ActiveValue::Set(certificate_pem.to_string()),
            key_pem: ActiveValue::NotSet,
            algorithm: ActiveValue::NotSet,
            retired_at: ActiveValue::NotSet,
            created_at: ActiveValue::NotSet,
            updated_at: ActiveValue::Set(now.unix_timestamp()),
        };
        certificate_authority::Entity::update(model)
            .exec(conn)
            .await
            .map_err(|e| anyhow!("updating the legacy certificate authority: {e}"))?;
        Ok(())
    }

    /// Loads the ML-DSA-87 root from row 2, or creates it. Signs the certificate again with the
    /// same key when it nears its end. Never creates a second key.
    pub async fn ensure_root<C: ConnectionTrait>(conn: &C, now: OffsetDateTime) -> Result<RootCa> {
        let row = certificate_authority::Entity::find_by_id(CaGeneration::Root.row_id())
            .one(conn)
            .await?;

        let Some(row) = row else {
            let (certificate_pem, key_pem) = RootCertificate::generate(now)?;
            let root = RootCa::new(certificate_pem, key_pem, now.unix_timestamp())?;
            let stamp = now.unix_timestamp();
            let model = certificate_authority::ActiveModel {
                id: ActiveValue::Set(CaGeneration::Root.row_id()),
                certificate_pem: ActiveValue::Set(root.certificate_pem().to_string()),
                key_pem: ActiveValue::Set(Some(root.key_pem().to_string())),
                algorithm: ActiveValue::Set(CaGeneration::Root.algorithm().to_string()),
                retired_at: ActiveValue::Set(None),
                created_at: ActiveValue::Set(stamp),
                updated_at: ActiveValue::Set(stamp),
            };
            certificate_authority::Entity::insert(model)
                .exec(conn)
                .await
                .map_err(|e| anyhow!("storing the root certificate authority: {e}"))?;
            return Ok(root);
        };

        let key_pem = row
            .key_pem
            .ok_or_else(|| anyhow!("the stored root certificate authority has no key"))?;
        let root = RootCa::new(row.certificate_pem, key_pem, row.created_at)?;
        if !RootCertificate::needs_resign(root.certificate_pem(), now) {
            return Ok(root);
        }

        let signed = RootCertificate::sign(&root.signing_key()?, now)?;
        let resigned = RootCa::new(signed, root.key_pem().to_string(), root.created_at())?;
        let model = certificate_authority::ActiveModel {
            id: ActiveValue::Unchanged(CaGeneration::Root.row_id()),
            certificate_pem: ActiveValue::Set(resigned.certificate_pem().to_string()),
            key_pem: ActiveValue::NotSet,
            algorithm: ActiveValue::NotSet,
            retired_at: ActiveValue::NotSet,
            created_at: ActiveValue::NotSet,
            updated_at: ActiveValue::Set(now.unix_timestamp()),
        };
        certificate_authority::Entity::update(model)
            .exec(conn)
            .await
            .map_err(|e| anyhow!("updating the root certificate authority: {e}"))?;
        Ok(resigned)
    }

    /// Clears the key of row 1 and records the retirement. A no-op when row 1 is missing or
    /// already retired.
    pub async fn retire_legacy<C: ConnectionTrait>(conn: &C, now: OffsetDateTime) -> Result<()> {
        let Some(row) = certificate_authority::Entity::find_by_id(CaGeneration::Legacy.row_id())
            .one(conn)
            .await?
        else {
            return Ok(());
        };
        if row.retired_at.is_some() {
            return Ok(());
        }
        let stamp = now.unix_timestamp();
        let model = certificate_authority::ActiveModel {
            id: ActiveValue::Unchanged(CaGeneration::Legacy.row_id()),
            certificate_pem: ActiveValue::NotSet,
            key_pem: ActiveValue::Set(None),
            algorithm: ActiveValue::NotSet,
            retired_at: ActiveValue::Set(Some(stamp)),
            created_at: ActiveValue::NotSet,
            updated_at: ActiveValue::Set(stamp),
        };
        certificate_authority::Entity::update(model)
            .exec(conn)
            .await
            .map_err(|e| anyhow!("retiring the legacy certificate authority: {e}"))?;
        curia::info!("Retired the legacy certificate authority and cleared its key.");
        Ok(())
    }

    /// The certificate that names the deployment: row 1 when it exists, retired or not,
    /// else row 2.
    pub async fn identity_certificate<C: ConnectionTrait>(conn: &C) -> Result<String> {
        for generation in [CaGeneration::Legacy, CaGeneration::Root] {
            if let Some(row) = certificate_authority::Entity::find_by_id(generation.row_id())
                .one(conn)
                .await?
            {
                return Ok(row.certificate_pem);
            }
        }
        Err(anyhow!("the database holds no certificate authority"))
    }

}
