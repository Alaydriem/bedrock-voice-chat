use anyhow::Context;
use common::Game;
use common::request::CodeLoginRequest;
use common::request::admin::{
    BanishUserRequest, ClearPermissionRequest, CreateUserRequest, GenerateCodeRequest,
    PairingRequest, SetPermissionRequest,
};
use common::response::LoginResponse;
use common::response::admin::{
    AccessTokenListResponse, BanishedUserResponse, CreatedUserResponse, GeneratedCodeResponse,
    LegacyTokenResponse, MintedTokenResponse, PairedPeersResponse, PairingCodeResponse,
    PeerLinkResponse, PermissionListResponse, RelayWorldsResponse,
};
use common::response::JsonMessage;
use common::response::auth::IntrospectResponse;
use common::rustls::BvcClientTls;
use reqwest::{Client, Method, StatusCode};
use serde::{Serialize, de::DeserializeOwned};

use super::api_error::AdminApiError;
use super::api_transport_error::AdminTransportError;
use crate::identity::{Identity, IdentityResolver, IdentityStore};

pub struct AdminApiClient {
    base_url: String,
    http: Client,
}

impl AdminApiClient {
    pub fn new(identity: &Identity) -> Result<Self, anyhow::Error> {
        Self::build(
            &identity.server_url,
            &identity.cert_pem,
            &identity.key_pem,
            &identity.ca_pem,
        )
    }

    pub fn from_active_identity(explicit: Option<&str>) -> Result<Self, anyhow::Error> {
        let slot = IdentityResolver::active(explicit)?;
        let identity = IdentityStore::load(&slot)?;
        Self::new(&identity)
    }

    fn build(
        base_url: &str,
        cert_pem: &str,
        key_pem: &str,
        ca_pem: &str,
    ) -> Result<Self, anyhow::Error> {
        let mut combined = Vec::with_capacity(cert_pem.len() + key_pem.len() + 1);
        combined.extend_from_slice(cert_pem.as_bytes());
        combined.push(b'\n');
        combined.extend_from_slice(key_pem.as_bytes());

        let combined = String::from_utf8(combined).context("client cert/key is not UTF-8")?;
        let client_identity = BvcClientTls::identity_from_pem(&combined)
            .context("parse client cert/key as a TLS identity")?;

        let http = BvcClientTls::http_client_builder(Some(ca_pem), Some(client_identity))
            .context("build TLS 1.3 client configuration")?
            .https_only(true)
            .build()
            .context("build reqwest client")?;

        Ok(AdminApiClient {
            base_url: base_url.trim_end_matches('/').to_string(),
            http,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    /// Single dispatch point for every admin call. Body is optional (None for GET/DELETE-without-body).
    async fn request<Req, Res>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Req>,
    ) -> Result<Res, AdminApiError>
    where
        Req: Serialize + ?Sized,
        Res: DeserializeOwned,
    {
        let mut req = self.http.request(method, self.url(path));
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AdminApiError::Transport(AdminTransportError::Request(e)))?;
        Self::parse_json(resp).await
    }

    /// Like `request`, but the route returns no body (204 / status-only).
    async fn request_unit<Req>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Req>,
    ) -> Result<(), AdminApiError>
    where
        Req: Serialize + ?Sized,
    {
        let mut req = self.http.request(method, self.url(path));
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AdminApiError::Transport(AdminTransportError::Request(e)))?;
        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }
        Err(Self::map_error(status, resp).await)
    }

    pub async fn create_user(
        &self,
        req: &CreateUserRequest,
    ) -> Result<CreatedUserResponse, AdminApiError> {
        self.request(Method::POST, "/api/admin/user", Some(req))
            .await
    }

    pub async fn banish_user(
        &self,
        req: &BanishUserRequest,
    ) -> Result<BanishedUserResponse, AdminApiError> {
        self.request(Method::PATCH, "/api/admin/user/banish", Some(req))
            .await
    }

    pub async fn generate_code(
        &self,
        req: &GenerateCodeRequest,
    ) -> Result<GeneratedCodeResponse, AdminApiError> {
        self.request(Method::POST, "/api/admin/user/code", Some(req))
            .await
    }

    pub async fn set_permission(&self, req: &SetPermissionRequest) -> Result<(), AdminApiError> {
        self.request_unit(Method::PUT, "/api/admin/permission", Some(req))
            .await
    }

    pub async fn clear_permission(
        &self,
        req: &ClearPermissionRequest,
    ) -> Result<(), AdminApiError> {
        self.request_unit(Method::DELETE, "/api/admin/permission", Some(req))
            .await
    }

    pub async fn list_permissions(
        &self,
        gamertag: &str,
        game: &Game,
    ) -> Result<PermissionListResponse, AdminApiError> {
        let path = format!(
            "/api/admin/permission/{}/{}",
            game.as_str(),
            Self::encode_segment(gamertag)
        );
        self.request::<(), _>(Method::GET, &path, None).await
    }

    pub async fn relay_peerlink(&self) -> Result<PeerLinkResponse, AdminApiError> {
        self.request::<(), _>(Method::GET, "/api/admin/relay/peerlink", None)
            .await
    }

    pub async fn relay_pair(
        &self,
        label: &str,
        ttl_secs: u64,
    ) -> Result<PairingCodeResponse, AdminApiError> {
        let request = PairingRequest {
            label: label.to_string(),
            ttl_secs: Some(ttl_secs),
        };

        self.request(Method::POST, "/api/admin/relay/pair", Some(&request))
            .await
    }

    pub async fn relay_paired(&self) -> Result<PairedPeersResponse, AdminApiError> {
        self.request::<(), _>(Method::GET, "/api/admin/relay/paired", None)
            .await
    }

    pub async fn relay_unpair(&self, label: &str) -> Result<PairedPeersResponse, AdminApiError> {
        // A label reaching a URL path is percent-encoded. An unencoded `#` truncates the
        // path at the fragment and the request silently addresses a different resource.
        let encoded = percent_encoding::utf8_percent_encode(
            label,
            percent_encoding::NON_ALPHANUMERIC,
        );
        let path = format!("/api/admin/relay/paired/{encoded}");

        self.request::<(), _>(Method::DELETE, &path, None).await
    }

    pub async fn relay_worlds(&self) -> Result<RelayWorldsResponse, AdminApiError> {
        self.request::<(), _>(Method::GET, "/api/admin/relay/worlds", None)
            .await
    }

    pub async fn list_access_tokens(&self) -> Result<AccessTokenListResponse, AdminApiError> {
        self.request::<(), _>(Method::GET, "/api/admin/token", None)
            .await
    }

    pub async fn mint_access_token(&self) -> Result<MintedTokenResponse, AdminApiError> {
        self.request::<(), _>(Method::POST, "/api/admin/token", None)
            .await
    }

    pub async fn rotate_access_token(
        &self,
        id: &str,
    ) -> Result<MintedTokenResponse, AdminApiError> {
        self.request::<(), _>(Method::POST, &format!("/api/admin/token/{id}/rotate"), None)
            .await
    }

    pub async fn revoke_access_token(&self, id: &str) -> Result<(), AdminApiError> {
        self.request_unit::<()>(Method::DELETE, &format!("/api/admin/token/{id}"), None)
            .await
    }

    pub async fn legacy_access_token(&self) -> Result<LegacyTokenResponse, AdminApiError> {
        self.request::<(), _>(Method::GET, "/api/admin/token/legacy", None)
            .await
    }

    pub async fn introspect(&self) -> Result<IntrospectResponse, AdminApiError> {
        self.request::<(), _>(Method::GET, "/api/auth/introspect", None)
            .await
    }

    /// Unauthenticated POST to /api/auth/code.
    pub async fn login_with_code(
        base_url: &str,
        ca_pem: Option<&str>,
        request: &CodeLoginRequest,
    ) -> Result<LoginResponse, AdminApiError> {
        let client = Self::build_unauth_client(ca_pem).await?;

        let url = format!("{}/api/auth/code", base_url.trim_end_matches('/'));
        let resp = client
            .post(url)
            .header("Accept", "application/json")
            .json(request)
            .send()
            .await
            .map_err(|e| AdminApiError::Transport(AdminTransportError::Request(e)))?;
        Self::parse_json_message(resp).await
    }

    async fn build_unauth_client(ca_pem: Option<&str>) -> Result<Client, AdminApiError> {
        BvcClientTls::http_client_builder(ca_pem, None)
            .map_err(|e| AdminApiError::Transport(AdminTransportError::TlsConfig(e)))?
            .https_only(true)
            .build()
            .map_err(|e| AdminApiError::Transport(AdminTransportError::ClientBuild(e)))
    }

    async fn parse_json_message<T: DeserializeOwned>(
        resp: reqwest::Response,
    ) -> Result<T, AdminApiError> {
        let status = resp.status();
        if !status.is_success() {
            return Err(Self::map_error(status, resp).await);
        }

        let wrapper: JsonMessage<T> = resp
            .json()
            .await
            .map_err(|e| AdminApiError::Transport(AdminTransportError::JsonParse(e)))?;
        wrapper
            .data
            .ok_or_else(|| AdminApiError::Transport(AdminTransportError::EmptyData))
    }

    async fn parse_json<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T, AdminApiError> {
        let status = resp.status();
        if status.is_success() {
            return resp
                .json::<T>()
                .await
                .map_err(|e| AdminApiError::Transport(AdminTransportError::Decode(e)));
        }
        Err(Self::map_error(status, resp).await)
    }

    async fn map_error(status: StatusCode, resp: reqwest::Response) -> AdminApiError {
        let body = resp.text().await.unwrap_or_default();
        match status {
            StatusCode::NOT_FOUND => AdminApiError::NotFound,
            StatusCode::CONFLICT => AdminApiError::Conflict,
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => AdminApiError::Forbidden,
            StatusCode::BAD_REQUEST => AdminApiError::BadRequest(body),
            StatusCode::UPGRADE_REQUIRED => {
                let message = serde_json::from_str::<JsonMessage<serde_json::Value>>(&body)
                    .ok()
                    .and_then(|m| m.message)
                    .unwrap_or(body);
                AdminApiError::UpgradeRequired(message)
            }
            other => AdminApiError::Unexpected(other, body),
        }
    }

    fn encode_segment(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(b as char);
                }
                _ => out.push_str(&format!("%{:02X}", b)),
            }
        }
        out
    }
}
