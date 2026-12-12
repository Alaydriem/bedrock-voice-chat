use serde_json::json;

use crate::config::AcmeProviderKind;
use crate::services::acme::AcmeError;

use super::DnsFailure;

/// acme-dns (joohoi/acme-dns) integration: the operator pre-registers an
/// account and CNAMEs `_acme-challenge.<domain>` at the delegated subdomain,
/// so this credential can only ever touch one TXT record.
pub struct AcmeDnsProvider {
    server_url: String,
    username: String,
    password: String,
    subdomain: String,
    client: reqwest::Client,
}

impl AcmeDnsProvider {
    pub fn new(server_url: &str, username: &str, password: &str, subdomain: &str) -> Self {
        Self {
            server_url: server_url.trim_end_matches('/').to_string(),
            username: username.to_string(),
            password: password.to_string(),
            subdomain: subdomain.to_string(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn publish_txt(&self, domain: &str, value: &str) -> Result<(), AcmeError> {
        let response = self
            .client
            .post(format!("{}/update", self.server_url))
            .header("X-Api-User", &self.username)
            .header("X-Api-Key", &self.password)
            .json(&json!({
                "subdomain": self.subdomain,
                "txt": value,
            }))
            .send()
            .await
            .map_err(|e| Self::error(DnsFailure::Unreachable, domain, e.to_string()))?;

        let status = response.status();
        if status.is_success() {
            return Ok(());
        }

        let body = response.text().await.unwrap_or_default();
        let detail = format!("{status} {}", body.trim()).trim().to_string();
        let failure = match status.as_u16() {
            401 | 403 => DnsFailure::Credentials,
            400..=499 => DnsFailure::Record,
            _ => DnsFailure::Unreachable,
        };
        Err(Self::error(failure, domain, detail))
    }

    /// acme-dns keeps a two-value rotation internally; there is nothing to
    /// delete.
    pub async fn cleanup_txt(&self, _domain: &str) -> Result<(), AcmeError> {
        Ok(())
    }

    fn error(failure: DnsFailure, domain: &str, detail: String) -> AcmeError {
        AcmeError::Dns {
            provider: AcmeProviderKind::AcmeDns,
            failure,
            domain: domain.to_string(),
            detail,
        }
    }
}
