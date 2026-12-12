//! ACME DNS-01 certificate management: issuance, storage, and renewal.

mod acme_error;
mod cert_paths;
mod challenge_error;
mod expiry;
mod issuance_retry;
mod propagation;
pub mod provider;
mod storage;
mod storage_error;

pub use acme_error::AcmeError;
pub use cert_paths::AcmeCertPaths;
pub use challenge_error::AcmeChallengeError;
pub use expiry::CertificateExpiry;
pub use issuance_retry::IssuanceRetry;
pub use propagation::PropagationChecker;
pub use provider::{
    AcmeDnsProvider, CloudflareProvider, DnsAdvice, DnsFailure, DnsProvider, DnsProviderGuidance,
};
pub use storage::AcmeStorage;
pub use storage_error::AcmeStorageError;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tokio_util::sync::CancellationToken;
use common::curia;

use crate::config::Acme;

// Renew when fewer than 30 days of validity remain; check daily.
const RENEWAL_WINDOW: Duration = Duration::from_secs(30 * 86400);
const RENEWAL_CHECK_INTERVAL: Duration = Duration::from_secs(86400);

/// Obtains and renews the HTTPS certificate via ACME DNS-01.
pub struct AcmeService {
    config: Acme,
    domains: Vec<String>,
    provider: DnsProvider,
    storage: AcmeStorage,
    propagation: PropagationChecker,
}

impl AcmeService {
    pub fn new(
        config: Acme,
        tls_names: &[String],
        certs_path: &str,
        conn: Arc<sea_orm::DatabaseConnection>,
    ) -> Result<Self> {
        let provider = DnsProvider::from_config(&config)?;
        Self::with_provider(config, tls_names, certs_path, conn, provider)
    }

    /// Builds the service around a provider the caller already holds.
    ///
    /// The relay provider's only parameter is an enrollment client, which `Acme`
    /// cannot carry, so it cannot be built from configuration the way the others are.
    pub fn with_provider(
        config: Acme,
        tls_names: &[String],
        certs_path: &str,
        conn: Arc<sea_orm::DatabaseConnection>,
        provider: DnsProvider,
    ) -> Result<Self> {
        config.validate(tls_names)?;
        let domains = config.effective_domains(tls_names)?;
        let storage = AcmeStorage::new(
            certs_path,
            conn,
            config.directory.clone(),
            domains.clone(),
        );
        Ok(Self {
            config,
            domains,
            provider,
            storage,
            propagation: PropagationChecker::new(),
        })
    }

    /// Returns the active certificate paths, issuing a fresh certificate
    /// first when none is stored or the stored one enters the renewal window.
    /// Startup issuance retries only failures that can heal by themselves. A refused
    /// credential or an unmanaged domain fails startup on the first attempt, with the
    /// error that names it.
    pub async fn ensure_certificate(&self) -> Result<AcmeCertPaths, AcmeError> {
        // Adopts an account and certificate a pre-database deployment left on disk, before
        // anything decides to issue. Re-registering and re-issuing both cost quota with the
        // provider, and neither is recoverable by trying again.
        self.storage
            .import_legacy()
            .await
            .map_err(AcmeError::Storage)?;

        if self
            .storage
            .load_certificate_valid_for(RENEWAL_WINDOW)
            .await
            .map_err(AcmeError::Storage)?
            .is_some()
        {
            return Ok(self.paths());
        }

        if self
            .storage
            .load_certificate_any()
            .await
            .map_err(AcmeError::Storage)?
            .is_some()
        {
            curia::info!("The stored ACME certificate is expiring; renewing", { "domains": format!("{:?}", self.domains) });
            if let Err(e) = self.issue().await {
                curia::warn!("ACME renewal failed; serving the stored certificate", { "error": e.to_string() });
            }
            return Ok(self.paths());
        }

        curia::info!(
            "Getting a TLS certificate. This can take up to 5 minutes.",
            { "domains": format!("{:?}", self.domains), "provider": self.provider.kind().as_str() }
        );
        let mut attempt = 1u32;
        loop {
            let error = match self.issue().await {
                Ok(()) => return Ok(self.paths()),
                Err(e) => e,
            };
            let Some(delay) = IssuanceRetry::delay_after(attempt, &error) else {
                return Err(error);
            };
            curia::warn!(
                "ACME issuance failed; retrying",
                { "error": error.to_string(), "attempt": attempt, "retry_in_secs": delay.as_secs() }
            );
            tokio::time::sleep(delay).await;
            attempt += 1;
        }
    }

    fn paths(&self) -> AcmeCertPaths {
        AcmeCertPaths {
            certificate: self
                .storage
                .certificate_path()
                .to_string_lossy()
                .into_owned(),
            key: self.storage.key_path().to_string_lossy().into_owned(),
        }
    }

    /// True when a renewal was performed.
    pub async fn renew_if_needed(&self) -> Result<bool, AcmeError> {
        if self
            .storage
            .load_certificate_valid_for(RENEWAL_WINDOW)
            .await
            .map_err(AcmeError::Storage)?
            .is_some()
        {
            return Ok(false);
        }
        curia::info!("ACME certificate entering renewal window; renewing", { "domains": format!("{:?}", self.domains) });
        self.issue().await?;
        Ok(true)
    }

    /// Daily renewal loop under the runtime's cancellation tree. Sends on
    /// `renewed_tx` after a successful renewal so the runtime can bounce the
    /// HTTP listener. Errors are logged and retried next tick — an
    /// unreachable CA today is not fatal while the current cert is valid.
    pub fn spawn_renewal(
        self: Arc<Self>,
        cancel: CancellationToken,
        renewed_tx: tokio::sync::mpsc::Sender<()>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(RENEWAL_CHECK_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // The first tick fires immediately; harmless, since issuance just
            // happened at startup.
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = interval.tick() => {
                        match self.renew_if_needed().await {
                            Ok(true) => {
                                let _ = renewed_tx.send(()).await;
                            }
                            Ok(false) => {}
                            Err(e) => curia::error!("ACME renewal attempt failed; will retry", { "error": e.to_string() }),
                        }
                    }
                }
            }
        })
    }

    /// One full DNS-01 issuance: order, publish TXT per authorization, wait
    /// for propagation, validate, finalize, persist.
    async fn issue(&self) -> Result<(), AcmeError> {
        let account = self.load_or_create_account().await?;
        let provider = self.provider.kind();

        let identifiers: Vec<instant_acme::Identifier> = self
            .domains
            .iter()
            .map(|d| instant_acme::Identifier::Dns(d.clone()))
            .collect();
        let mut order = account
            .new_order(&instant_acme::NewOrder::new(&identifiers))
            .await
            .map_err(|e| self.ca_error("order", e))?;

        // Publish a TXT record per pending authorization, confirm public
        // visibility, then mark the challenge ready. Sequential on purpose:
        // few domains, and it keeps borrow scopes simple.
        let mut published: Vec<String> = Vec::new();
        let mut authorizations = order.authorizations();
        while let Some(result) = authorizations.next().await {
            let mut authz = result.map_err(|e| self.ca_error("authorization", e))?;
            if !matches!(authz.status, instant_acme::AuthorizationStatus::Pending) {
                continue;
            }
            let mut challenge = authz
                .challenge(instant_acme::ChallengeType::Dns01)
                .ok_or(AcmeChallengeError::NoDns01Offered)?;
            let domain = challenge.identifier().to_string();
            let txt_value = challenge.key_authorization().dns_value();
            let fqdn = format!("_acme-challenge.{domain}");

            curia::info!("Publishing the DNS challenge", { "domain": domain.clone(), "provider": provider.as_str() });
            self.provider.publish_txt(&domain, &txt_value).await?;
            published.push(domain.clone());

            curia::info!(
                "Published the DNS challenge; waiting for public DNS (up to 300 s)",
                { "domain": domain.clone(), "provider": provider.as_str() }
            );
            if !self.propagation.wait_for_txt(&fqdn, &txt_value).await {
                return Err(AcmeError::Dns {
                    provider,
                    failure: DnsFailure::Propagation,
                    domain,
                    detail: format!("{} s", self.propagation.timeout().as_secs()),
                });
            }

            curia::info!(
                "Public DNS shows the challenge; the certificate authority is validating it",
                { "domain": domain.clone(), "provider": provider.as_str() }
            );
            challenge
                .set_ready()
                .await
                .map_err(|e| self.ca_error("challenge", e))?;
        }
        drop(authorizations);

        let retry = instant_acme::RetryPolicy::default();
        order
            .poll_ready(&retry)
            .await
            .map_err(|e| self.ca_error("validation", e))?;
        let private_key_pem = order
            .finalize()
            .await
            .map_err(|e| self.ca_error("finalization", e))?;
        let cert_chain_pem = order
            .poll_certificate(&retry)
            .await
            .map_err(|e| self.ca_error("certificate download", e))?;

        self.storage
            .store_certificate(&cert_chain_pem, &private_key_pem)
            .await
            .map_err(AcmeError::Storage)?;
        curia::info!("ACME certificate issued and stored", { "domains": format!("{:?}", self.domains) });

        for domain in published {
            if let Err(e) = self.provider.cleanup_txt(&domain).await {
                curia::error!("failed to clean up challenge TXT record", { "error": e.to_string(), "domain": domain });
            }
        }
        Ok(())
    }

    /// Reuses the persisted ACME account or registers a new one. The account
    /// key is generate-once, like ca.key.
    async fn load_or_create_account(&self) -> Result<instant_acme::Account, AcmeError> {
        let stored = self
            .storage
            .load_account_credentials()
            .await
            .map_err(AcmeError::Storage)?;
        if let Some(json) = stored {
            let credentials: instant_acme::AccountCredentials = serde_json::from_str(&json)
                .map_err(|e| AcmeError::Storage(e.into()))?;
            return instant_acme::Account::builder()
                .map_err(|e| self.ca_error("account", e))?
                .from_credentials(credentials)
                .await
                .map_err(|e| self.ca_error("account", e));
        }
        let (account, credentials) = instant_acme::Account::builder()
            .map_err(|e| self.ca_error("account", e))?
            .create(
                &instant_acme::NewAccount {
                    contact: &[&format!("mailto:{}", self.config.email)],
                    terms_of_service_agreed: true,
                    only_return_existing: false,
                },
                self.config.directory.clone(),
                None,
            )
            .await
            .map_err(|e| self.ca_error("account registration", e))?;
        let json = serde_json::to_string(&credentials).map_err(|e| AcmeError::Storage(e.into()))?;
        self.storage
            .store_account_credentials(&json)
            .await
            .map_err(AcmeError::Storage)?;
        Ok(account)
    }

    // A problem document is the CA answering; anything else means it was not reached.
    fn ca_error(&self, step: &'static str, error: instant_acme::Error) -> AcmeError {
        match error {
            instant_acme::Error::Api(problem) => AcmeError::CaRejected {
                step,
                status: problem.status,
                detail: problem.to_string(),
            },
            other => AcmeError::CaUnreachable {
                directory: self.config.directory.clone(),
                detail: other.to_string(),
            },
        }
    }
}
