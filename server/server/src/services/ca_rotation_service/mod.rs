//! Builds the deployment's certificate material at boot and keeps it current.
//!
//! The ML-DSA-87 root signs the server certificate and every player certificate. While the
//! P-256 legacy authority is in service, the server also presents a bridge certificate and
//! trusts the legacy authority for client certificates. Both end fifteen days after the root
//! was created, in a fixed order: the chain first, then the trusted roots, then the database.

mod error;
mod material;
mod state;
mod tick_outcome;

pub use error::CaRotationError;
pub use material::ServerCaMaterial;
pub use tick_outcome::CaTickOutcome;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use arc_swap::ArcSwap;
use common::curia;
use common::rustls::{QuicServerTlsProvider, SwappableCertResolver, SwappableClientVerifier};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use sea_orm::DatabaseConnection;
use time::OffsetDateTime;
use tokio::sync::{Mutex, watch};

use crate::runtime::CaStore;
use crate::runtime::ca_cert::{BridgeCertificate, BridgeSchedule, CaCertManager, ServerCertificate};
use crate::runtime::ca_store::{CaDiskMaterial, LegacyCa, RootCa};
use state::RotationState;

const END_MARKER: &str = "-----END CERTIFICATE-----";

pub struct CaRotationService {
    db: Arc<DatabaseConnection>,
    certs_path: String,
    san_strings: Vec<String>,
    root: RootCa,
    state: Mutex<RotationState>,
    material: ArcSwap<ServerCaMaterial>,
    certificates: Arc<SwappableCertResolver>,
    mandatory_verifier: Arc<SwappableClientVerifier>,
    optional_verifier: Arc<SwappableClientVerifier>,
    chain_changes: watch::Sender<u64>,
}

impl CaRotationService {
    /// Imports the legacy authority when the database has none, re-signs it when it is due,
    /// loads or creates the root, retires the legacy authority when its time has passed, and
    /// builds the chain and the trusted roots the listeners share.
    pub async fn new_shared(
        db: Arc<DatabaseConnection>,
        certs_path: String,
        san_strings: Vec<String>,
        now: OffsetDateTime,
    ) -> Result<Arc<Self>> {
        CaStore::import_legacy_from_disk(db.as_ref(), &certs_path, now).await?;

        let mut legacy = CaStore::active_legacy(db.as_ref()).await?;
        if let Some(current) = &legacy
            && let Some(resigned) = CaCertManager::resign_legacy(
                current.certificate_pem(),
                current.key_pem(),
                &san_strings,
                now,
            )?
        {
            CaStore::update_legacy_certificate(db.as_ref(), &resigned, now).await?;
            legacy = CaStore::active_legacy(db.as_ref()).await?;
        }

        let root = CaStore::ensure_root(db.as_ref(), now).await?;
        let legacy_key_on_disk = legacy.as_ref().map(|l| l.key_pem().to_string());

        let mut retirement_pending = false;
        if legacy.is_some() && BridgeSchedule::is_due(root.created_at(), now.unix_timestamp()) {
            if let Err(e) = CaStore::retire_legacy(db.as_ref(), now).await {
                curia::error!(
                    "could not retire the legacy certificate authority; the next tick tries again",
                    { "error": format!("{e:#}") }
                );
                retirement_pending = true;
            }
            legacy = None;
        }

        let identity = CaStore::identity_certificate(db.as_ref()).await?;
        let dir = PathBuf::from(&certs_path);
        CaDiskMaterial::write_root(&dir, &root, Some(&identity), legacy_key_on_disk.as_deref())?;

        let existing = CaDiskMaterial::read_server(&dir);
        let reusable = existing.as_ref().and_then(|(chain, key)| {
            let first = Self::split_chain(chain).into_iter().next()?;
            (!ServerCertificate::needs_reissue(&first, key, &root, &san_strings, now))
                .then(|| (first, key.clone()))
        });
        let (server_certificate_pem, server_key_pem) = match reusable {
            Some(pair) => pair,
            None => Self::issue_server(&root, &san_strings, now)?,
        };

        let bridge_pem = match &legacy {
            Some(active) => Some(match existing
                .as_ref()
                .and_then(|(chain, _)| Self::reusable_bridge(chain, &root, active))
            {
                Some(bridge) => bridge,
                None => Self::normalise(&BridgeCertificate::issue(active, &root, now)?),
            }),
            None => None,
        };

        let state = RotationState {
            server_certificate_pem,
            server_key_pem,
            bridge_pem,
            legacy_certificate: legacy.as_ref().map(LegacyCa::certificate_der),
            retirement_pending,
            server_write_pending: false,
        };
        let material = Self::snapshot(&root, &state)?;
        let chain_pem = material.server_chain_pem();
        let on_disk = existing.as_ref().map(|(chain, key)| (chain.as_str(), key.as_str()));
        if on_disk != Some((chain_pem.as_str(), state.server_key_pem.as_str())) {
            CaDiskMaterial::write_server(&dir, &chain_pem, &state.server_key_pem)?;
        }

        let certificates = SwappableCertResolver::new_shared(
            material.quic_chain(),
            PrivateKeyDer::from_pem_slice(state.server_key_pem.as_bytes())
                .context("reading the server key")?,
        )?;
        let mandatory_verifier = SwappableClientVerifier::new_shared(material.client_roots(), false)?;
        let optional_verifier = SwappableClientVerifier::new_shared(material.client_roots(), true)?;
        let (chain_changes, _) = watch::channel(0);

        curia::info!(
            "certificate authority ready",
            { "bridge_active": material.bridge_active(), "retirement_pending": retirement_pending }
        );

        Ok(Arc::new(Self {
            db,
            certs_path,
            san_strings,
            root,
            state: Mutex::new(state),
            material: ArcSwap::from_pointee(material),
            certificates,
            mandatory_verifier,
            optional_verifier,
            chain_changes,
        }))
    }

    /// One pass of the hourly check. Retires the bridge when it is due, else renews the
    /// server certificate when it needs it.
    pub async fn tick(&self, now: OffsetDateTime) -> Result<CaTickOutcome> {
        let mut state = self.state.lock().await;

        if state.server_write_pending {
            match CaDiskMaterial::write_server(
                Path::new(&self.certs_path),
                &state.server_certificate_pem,
                &state.server_key_pem,
            ) {
                Ok(()) => state.server_write_pending = false,
                Err(e) => curia::error!(
                    "could not write server.crt after the bridge retired; the next tick tries again",
                    { "error": format!("{e:#}") }
                ),
            }
        }

        if state.retirement_pending {
            CaStore::retire_legacy(self.db.as_ref(), now).await?;
            state.retirement_pending = false;
            return Ok(CaTickOutcome::BridgeRetired);
        }

        if state.bridge_pem.is_some()
            && BridgeSchedule::is_due(self.root.created_at(), now.unix_timestamp())
        {
            let server = Self::der(&state.server_certificate_pem)?;
            let key = Self::key(&state.server_key_pem)?;
            self.certificates.replace(vec![server], key)?;
            // The disk copy serves file-path consumers only, so a failed write never keeps the
            // legacy authority trusted.
            if let Err(e) = CaDiskMaterial::write_server(
                Path::new(&self.certs_path),
                &state.server_certificate_pem,
                &state.server_key_pem,
            ) {
                curia::error!(
                    "could not write server.crt while retiring the bridge; the next tick tries again",
                    { "error": format!("{e:#}") }
                );
                state.server_write_pending = true;
            }
            self.chain_changes.send_modify(|count| *count += 1);

            let roots = vec![self.root.certificate_der()];
            self.mandatory_verifier.replace_roots(roots.clone())?;
            self.optional_verifier.replace_roots(roots)?;

            state.bridge_pem = None;
            state.legacy_certificate = None;
            state.retirement_pending = true;
            self.material.store(Arc::new(Self::snapshot(&self.root, &state)?));

            CaStore::retire_legacy(self.db.as_ref(), now).await?;
            state.retirement_pending = false;
            curia::info!("the P-256 bridge is retired");
            return Ok(CaTickOutcome::BridgeRetired);
        }

        let reissue = ServerCertificate::needs_reissue(
            &state.server_certificate_pem,
            &state.server_key_pem,
            &self.root,
            &self.san_strings,
            now,
        );
        if !reissue {
            return Ok(CaTickOutcome::Unchanged);
        }

        let (certificate, key) = Self::issue_server(&self.root, &self.san_strings, now)?;
        state.server_certificate_pem = certificate;
        state.server_key_pem = key;
        let material = Self::snapshot(&self.root, &state)?;
        self.certificates.replace(
            material.quic_chain(),
            Self::key(&state.server_key_pem)?,
        )?;
        CaDiskMaterial::write_server(
            Path::new(&self.certs_path),
            &material.server_chain_pem(),
            &state.server_key_pem,
        )?;
        self.material.store(Arc::new(material));
        self.chain_changes.send_modify(|count| *count += 1);
        curia::info!("the server certificate is renewed");
        Ok(CaTickOutcome::ServerCertificateRenewed)
    }

    pub fn quic_tls(&self) -> QuicServerTlsProvider {
        QuicServerTlsProvider::new(
            self.certificates.clone(),
            self.mandatory_verifier.clone(),
        )
    }

    pub fn mandatory_verifier(&self) -> Arc<SwappableClientVerifier> {
        self.mandatory_verifier.clone()
    }

    pub fn optional_verifier(&self) -> Arc<SwappableClientVerifier> {
        self.optional_verifier.clone()
    }

    pub fn material(&self) -> Arc<ServerCaMaterial> {
        self.material.load_full()
    }

    /// A counter that rises each time the presented chain is replaced.
    pub fn presented_chain_changes(&self) -> watch::Receiver<u64> {
        self.chain_changes.subscribe()
    }

    /// The paths of `server.crt` and `server.key` in the certificate directory.
    pub fn server_certificate_paths(&self) -> (String, String) {
        let dir = Path::new(&self.certs_path);
        (
            dir.join("server.crt").to_string_lossy().into_owned(),
            dir.join("server.key").to_string_lossy().into_owned(),
        )
    }

    fn issue_server(
        root: &RootCa,
        san_strings: &[String],
        now: OffsetDateTime,
    ) -> Result<(String, String)> {
        let (certificate, key) = ServerCertificate::issue(root, san_strings, now)?;
        Ok((Self::normalise(&certificate), key))
    }

    fn snapshot(root: &RootCa, state: &RotationState) -> Result<ServerCaMaterial> {
        let mut quic_chain = vec![Self::der(&state.server_certificate_pem)?];
        let mut client_roots = vec![root.certificate_der()];
        let mut server_chain_pem = state.server_certificate_pem.clone();
        if let Some(bridge) = &state.bridge_pem {
            quic_chain.push(Self::der(bridge)?);
            server_chain_pem.push_str(bridge);
        }
        if let Some(legacy) = &state.legacy_certificate {
            client_roots.push(legacy.clone());
        }
        Ok(ServerCaMaterial {
            bridge_active: state.bridge_pem.is_some(),
            quic_chain,
            client_roots,
            root_pem: root.certificate_pem().to_string(),
            server_chain_pem,
            server_key_pem: state.server_key_pem.clone(),
        })
    }

    // The bridge already on disk, when it still certifies the root's key under the legacy
    // authority's name for the same period. A new one would change its bytes for no reason.
    fn reusable_bridge(chain: &str, root: &RootCa, legacy: &LegacyCa) -> Option<String> {
        use x509_parser::prelude::*;

        let bridge = Self::split_chain(chain).into_iter().nth(1)?;
        let bridge_der = Self::der(&bridge).ok()?;
        let (_, bridge_parsed) = X509Certificate::from_der(bridge_der.as_ref()).ok()?;
        let root_der = root.certificate_der();
        let (_, root_parsed) = X509Certificate::from_der(root_der.as_ref()).ok()?;
        let legacy_der = legacy.certificate_der();
        let (_, legacy_parsed) = X509Certificate::from_der(legacy_der.as_ref()).ok()?;

        let expected = BridgeSchedule::bridge_not_after(root.created_at()).unix_timestamp();
        let same_key = bridge_parsed.public_key().raw == root_parsed.public_key().raw;
        let same_issuer =
            bridge_parsed.issuer().as_raw() == legacy_parsed.subject().as_raw();
        let same_end = bridge_parsed.validity().not_after.timestamp() == expected;
        (same_key && same_issuer && same_end).then_some(bridge)
    }

    fn split_chain(chain: &str) -> Vec<String> {
        let mut certificates = Vec::new();
        let mut rest = chain;
        while let Some(at) = rest.find(END_MARKER) {
            let end = at + END_MARKER.len();
            certificates.push(Self::normalise(&rest[..end]));
            rest = &rest[end..];
        }
        certificates
    }

    fn normalise(pem: &str) -> String {
        format!("{}\n", pem.replace("\r\n", "\n").trim())
    }

    fn der(pem: &str) -> Result<CertificateDer<'static>, CaRotationError> {
        CertificateDer::from_pem_slice(pem.as_bytes()).map_err(CaRotationError::ReadCertificate)
    }

    fn key(pem: &str) -> Result<PrivateKeyDer<'static>, CaRotationError> {
        PrivateKeyDer::from_pem_slice(pem.as_bytes()).map_err(CaRotationError::ReadServerKey)
    }
}
