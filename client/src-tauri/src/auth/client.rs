use anyhow::anyhow;
use common::request::{CodeLoginRequest, LoginRequest};
use common::consts::version::PROTOCOL_VERSION;
use common::response::ApiConfigResponse;
use common::response::api::config::ProtocolCompatibility;
use common::response::{JsonMessage, LoginResponse};
use tauri_plugin_http::reqwest::StatusCode;

use crate::auth::LoginFailure;
use crate::auth::LoginHttpClient;
use crate::auth::ServerCheckClassifier;
use common::structs::reachability::{
    AddressFamilyPreference, ServerCheckFailure, ServerCheckReport,
};
use tauri_plugin_curia::curia;

/// Every `server` argument below is a resolved base URL (`https://host:port`), not the saved
/// server string.
pub struct AuthClient;

impl AuthClient {
    const CODE_AUTH_ENDPOINT: &'static str = "api/auth/code";

    /// The unauthenticated `/api/config` the sign-in screen reads to learn the server's
    /// OAuth client id.
    ///
    /// Uses the login client so the screen's verdict is measured over the same transport as
    /// the sign-in it precedes.
    pub(crate) async fn fetch_public_config(
        server: String,
        preference: AddressFamilyPreference,
    ) -> ServerCheckReport {
        let endpoint = super::ServerUrlPath::join(&server, LoginHttpClient::CONFIG_ENDPOINT);
        let client = LoginHttpClient::build(preference);

        let response = match client.get(&endpoint).send().await {
            Ok(response) => response,
            Err(e) => {
                let detail = LoginFailure::describe(&endpoint, &e);
                let failure = ServerCheckClassifier::classify(&e);
                curia::warn!("login request failed", {
                    error: detail.clone(),
                    failure: format!("{:?}", failure),
                });
                return ServerCheckReport::Failed { failure, detail };
            }
        };

        let status = response.status();
        if status != StatusCode::OK {
            return ServerCheckReport::Failed {
                failure: ServerCheckClassifier::for_status(status.as_u16()),
                detail: format!("{} returned HTTP {}", endpoint, status),
            };
        }

        match response.json::<ApiConfigResponse>().await {
            Ok(config) => ServerCheckReport::Reachable { config },
            Err(e) => ServerCheckReport::Failed {
                failure: ServerCheckFailure::UnreadableConfig,
                detail: format!(
                    "{} answered with a configuration this build cannot read: {}",
                    endpoint, e
                ),
            },
        }
    }

    /// Reads the server's protocol before a login is posted. A mismatch is refused here,
    /// so a code is never sent to a server that would refuse it.
    async fn check_compatibility(
        server: &str,
        preference: AddressFamilyPreference,
    ) -> Result<ProtocolCompatibility, anyhow::Error> {
        match Self::fetch_public_config(server.to_string(), preference).await {
            ServerCheckReport::Failed { detail, .. } => Err(anyhow!(detail)),
            ServerCheckReport::Reachable { config } => {
                let comparison =
                    ProtocolCompatibility::between(&config.protocol_version, PROTOCOL_VERSION);
                match comparison.fault_code() {
                    Some(code) => Err(anyhow!(
                        "{code}: server protocol {}, app protocol {}",
                        config.protocol_version,
                        PROTOCOL_VERSION
                    )),
                    None => Ok(comparison),
                }
            }
        }
    }

    /// Turns the server's 426 body into the error text the screens route on.
    async fn upgrade_required(
        response: tauri_plugin_http::reqwest::Response,
        comparison: &ProtocolCompatibility,
    ) -> anyhow::Error {
        let code = if comparison.client_too_old {
            "VER01"
        } else {
            "VER02"
        };
        let body = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<JsonMessage<serde_json::Value>>(&body)
            .ok()
            .and_then(|m| m.message)
            .unwrap_or(body);
        anyhow!("{code}: {message}")
    }

    pub(crate) async fn server_login(
        server: String,
        code: String,
        redirect: String,
        preference: AddressFamilyPreference,
    ) -> Result<LoginResponse, anyhow::Error> {
        let comparison = Self::check_compatibility(&server, preference).await?;

        let payload = LoginRequest::new(code.clone(), redirect);

        let endpoint = super::ServerUrlPath::join(&server, LoginHttpClient::AUTH_ENDPOINT);
        let client = LoginHttpClient::build(preference);

        match client
            .post(endpoint.clone())
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .json(&payload)
            .send()
            .await
        {
            Ok(response) => match response.status() {
                StatusCode::OK => match response.json::<JsonMessage<LoginResponse>>().await {
                    Ok(message) => match message.data {
                        Some(data) => Ok(data),
                        None => Err(anyhow!("Login response contained no data")),
                    },
                    Err(e) => {
                        curia::error!("login response could not be parsed", { error: e.to_string() });
                        Err(anyhow!("Login response could not be parsed"))
                    }
                },
                StatusCode::UPGRADE_REQUIRED => {
                    Err(Self::upgrade_required(response, &comparison).await)
                }
                // The server answers 403 when the account authenticated with Xbox Live
                // but is not authorized on this server (not registered, or banished).
                StatusCode::FORBIDDEN => Err(anyhow!(
                    "403 Forbidden: the server denied access for this account"
                )),
                // The sign-in itself did not complete: the authorization code was spent,
                // expired, or refused. Retryable, and nothing to do with the account — so the
                // wording avoids the words the caller reads as a denial.
                StatusCode::UNAUTHORIZED => Err(anyhow!(
                    "401 Unauthorized: the sign-in did not complete; please sign in again"
                )),
                // Upstream identity providers, not us and not the account.
                StatusCode::BAD_GATEWAY => Err(anyhow!(
                    "502 Bad Gateway: Xbox Live could not be reached; please try again"
                )),
                status => Err(anyhow!("Login failed: server returned HTTP {}", status)),
            },
            Err(e) => {
                let message = LoginFailure::describe(&endpoint, &e);
                curia::error!("login request failed", { error: message.clone() });
                Err(anyhow!(message))
            }
        }
    }

    pub(crate) async fn code_login(
        server: String,
        code: String,
        preference: AddressFamilyPreference,
    ) -> Result<LoginResponse, anyhow::Error> {
        let comparison = Self::check_compatibility(&server, preference).await?;

        let payload = CodeLoginRequest::new(code);

        let endpoint = super::ServerUrlPath::join(&server, Self::CODE_AUTH_ENDPOINT);
        let client = LoginHttpClient::build(preference);

        match client
            .post(endpoint.clone())
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .json(&payload)
            .send()
            .await
        {
            Ok(response) => match response.status() {
                StatusCode::OK => match response.json::<JsonMessage<LoginResponse>>().await {
                    Ok(message) => match message.data {
                        Some(data) => Ok(data),
                        None => Err(anyhow!("Login response contained no data")),
                    },
                    Err(e) => {
                        curia::error!("login response could not be parsed", { error: e.to_string() });
                        Err(anyhow!("Login response could not be parsed"))
                    }
                },
                StatusCode::UPGRADE_REQUIRED => {
                    Err(Self::upgrade_required(response, &comparison).await)
                }
                _ => {
                    curia::error!("code login returned a non-200 status", {
                        status: response.status().as_u16(),
                    });
                    Err(anyhow!(
                        "Login failed: server returned HTTP {}",
                        response.status()
                    ))
                }
            },
            Err(e) => {
                let message = LoginFailure::describe(&endpoint, &e);
                curia::error!("code login request failed", { error: message.clone() });
                Err(anyhow!(message))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_server_login() {
        let server = "https://local.bedrockvc.stream".to_string();
        let code = "test_code".to_string();
        let redirect = "http://localhost:3000/redirect".to_string();

        let result = AuthClient::server_login(
            server,
            code,
            redirect,
            AddressFamilyPreference::PreferIpv4,
        )
        .await;

        assert!(result.is_err(), "Expected login to fail for test data");
    }
}
