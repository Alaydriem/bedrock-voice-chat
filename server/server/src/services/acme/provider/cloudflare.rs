use serde_json::{Value, json};

use crate::config::AcmeProviderKind;
use crate::services::acme::AcmeError;

use super::DnsFailure;

const DEFAULT_API_BASE: &str = "https://api.cloudflare.com/client/v4";
const NO_REASON: &str = "Cloudflare gave no reason";

/// Cloudflare DNS API integration. The token must be scoped to the single
/// zone with DNS-edit permission only — never a global key.
pub struct CloudflareProvider {
    api_token: String,
    api_base: String,
    client: reqwest::Client,
}

impl CloudflareProvider {
    pub fn new(api_token: &str) -> Self {
        Self::new_with_base(api_token, DEFAULT_API_BASE)
    }

    pub fn new_with_base(api_token: &str, api_base: &str) -> Self {
        Self {
            api_token: api_token.to_string(),
            api_base: api_base.trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn publish_txt(&self, domain: &str, value: &str) -> Result<(), AcmeError> {
        let zone_id = self.find_zone_id(domain).await?;
        let record_name = format!("_acme-challenge.{domain}");
        let response = self
            .send_json(
                self.client
                    .post(format!("{}/zones/{}/dns_records", self.api_base, zone_id))
                    .bearer_auth(&self.api_token)
                    .json(&json!({
                        "type": "TXT",
                        "name": record_name,
                        "content": value,
                        "ttl": 60,
                    })),
                domain,
            )
            .await?;
        if !Self::succeeded(&response) {
            return Err(Self::error(DnsFailure::Record, domain, Self::reason(&response)));
        }
        Ok(())
    }

    pub async fn cleanup_txt(&self, domain: &str) -> Result<(), AcmeError> {
        let zone_id = self.find_zone_id(domain).await?;
        let record_name = format!("_acme-challenge.{domain}");
        let listing = self
            .send_json(
                self.client
                    .get(format!(
                        "{}/zones/{}/dns_records?type=TXT&name={}",
                        self.api_base, zone_id, record_name
                    ))
                    .bearer_auth(&self.api_token),
                domain,
            )
            .await?;
        if !Self::succeeded(&listing) {
            return Err(Self::error(DnsFailure::Record, domain, Self::reason(&listing)));
        }
        if let Some(records) = listing["result"].as_array() {
            for record in records {
                if let Some(id) = record["id"].as_str() {
                    let _ = self
                        .client
                        .delete(format!(
                            "{}/zones/{}/dns_records/{}",
                            self.api_base, zone_id, id
                        ))
                        .bearer_auth(&self.api_token)
                        .send()
                        .await;
                }
            }
        }
        Ok(())
    }

    /// Walks the domain's parent labels until a zone matches: for
    /// voice.eu.example.com it tries voice.eu.example.com, eu.example.com,
    /// then example.com.
    ///
    /// A refused lookup is a credential problem: Cloudflare answers a zone query the
    /// token may make with `success: true`, even when it matches nothing.
    async fn find_zone_id(&self, domain: &str) -> Result<String, AcmeError> {
        let labels: Vec<&str> = domain.split('.').collect();
        for start in 0..labels.len().saturating_sub(1) {
            let candidate = labels[start..].join(".");
            let response = self
                .send_json(
                    self.client
                        .get(format!("{}/zones?name={}", self.api_base, candidate))
                        .bearer_auth(&self.api_token),
                    domain,
                )
                .await?;
            if !Self::succeeded(&response) {
                return Err(Self::error(
                    DnsFailure::Credentials,
                    domain,
                    Self::reason(&response),
                ));
            }
            if let Some(id) = response["result"]
                .as_array()
                .and_then(|zones| zones.first())
                .and_then(|zone| zone["id"].as_str())
            {
                return Ok(id.to_string());
            }
        }
        Err(Self::error(
            DnsFailure::Domain,
            domain,
            "no zone the token can see contains it".to_string(),
        ))
    }

    // A reply that is not JSON (a proxy error page, an empty body) reads as an empty
    // object, so it is judged by the same `success` check as any other reply.
    async fn send_json(
        &self,
        request: reqwest::RequestBuilder,
        domain: &str,
    ) -> Result<Value, AcmeError> {
        let response = request
            .send()
            .await
            .map_err(|e| Self::error(DnsFailure::Unreachable, domain, e.to_string()))?;
        // A rate limit is Cloudflare declining to answer yet, not a verdict on the token.
        if response.status().is_server_error()
            || response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
        {
            return Err(Self::error(
                DnsFailure::Unreachable,
                domain,
                format!("Cloudflare answered {}", response.status()),
            ));
        }
        let body = response
            .text()
            .await
            .map_err(|e| Self::error(DnsFailure::Unreachable, domain, e.to_string()))?;
        Ok(serde_json::from_str(&body).unwrap_or_else(|_| json!({})))
    }

    fn succeeded(response: &Value) -> bool {
        response["success"] == Value::Bool(true)
    }

    fn reason(response: &Value) -> String {
        let messages: Vec<&str> = response["errors"]
            .as_array()
            .map(|errors| errors.iter().filter_map(|e| e["message"].as_str()).collect())
            .unwrap_or_default();
        if messages.is_empty() {
            NO_REASON.to_string()
        } else {
            messages.join("; ")
        }
    }

    fn error(failure: DnsFailure, domain: &str, detail: String) -> AcmeError {
        AcmeError::Dns {
            provider: AcmeProviderKind::Cloudflare,
            failure,
            domain: domain.to_string(),
            detail,
        }
    }
}
