use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use common::errors::{EndpointError, ModClientError};
use common::net::endpoint::{DefaultPortProbe, ServerEndpointService};
use common::net::srv::SrvResolver;
use common::rustls::BvcClientTls;
use common::structs::mod_client::{ModClientConfig, ModHttpRequest, ModHttpResponse};
use common::structs::network::{ServerAddress, ServerEndpoint};
use rustls::pki_types::CertificateDer;

use super::ModClientOptions;

/// A Java mod's HTTP client for the BVC server it reports to.
///
/// TLS is `BvcClientTls`, so the mod trusts exactly what the BVC apps trust, play names
/// included. The port is found the way the apps find it. Calls block, on a runtime this
/// client owns, so they must come from a thread of the caller's and never from a tokio
/// worker.
pub struct ModClient {
    runtime: tokio::runtime::Runtime,
    http: reqwest::Client,
    endpoints: ServerEndpointService,
    config: ModClientConfig,
    host: String,
    play_roots: Vec<CertificateDer<'static>>,
    address_overrides: Vec<(String, SocketAddr)>,
}

impl ModClient {
    const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
    const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
    const WORKER_THREADS: usize = 2;

    pub fn new(config: ModClientConfig, options: ModClientOptions) -> Result<Self, ModClientError> {
        let address = ServerAddress::parse(&config.server)
            .map_err(|e| ModClientError::Resolve(e.to_string()))?;

        let mut builder = BvcClientTls::http_client_builder_with_play_roots(
            options.play_roots.clone(),
            None,
            None,
        )
        .map_err(|e| ModClientError::Protocol(e.to_string()))?
        .connect_timeout(Self::CONNECT_TIMEOUT)
        .timeout(Self::REQUEST_TIMEOUT);
        for (host, addr) in &options.address_overrides {
            builder = builder.resolve(host, *addr);
        }
        let http = builder
            .build()
            .map_err(|e| ModClientError::Protocol(e.to_string()))?;

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(Self::WORKER_THREADS)
            .thread_name("bvc-mod-client")
            .enable_all()
            .build()
            .map_err(|e| ModClientError::Protocol(e.to_string()))?;

        let endpoints = ServerEndpointService::new(
            SrvResolver::new(options.resolver),
            DefaultPortProbe::new(options.probe_ports, DefaultPortProbe::BUDGET),
        );

        Ok(Self {
            runtime,
            http,
            endpoints,
            host: address.host().to_string(),
            config,
            play_roots: options.play_roots,
            address_overrides: options.address_overrides,
        })
    }

    pub fn new_shared(
        config: ModClientConfig,
        options: ModClientOptions,
    ) -> Result<Arc<Self>, ModClientError> {
        Ok(Arc::new(Self::new(config, options)?))
    }

    /// The host from `bvc-server`. Always the TLS name.
    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn access_token(&self) -> &str {
        &self.config.access_token
    }

    pub fn play_roots(&self) -> &[CertificateDer<'static>] {
        &self.play_roots
    }

    pub fn address_overrides(&self) -> &[(String, SocketAddr)] {
        &self.address_overrides
    }

    pub fn runtime(&self) -> &tokio::runtime::Runtime {
        &self.runtime
    }

    /// The endpoint requests go to now, from the cache while it lives.
    pub fn endpoint(&self) -> Result<ServerEndpoint, ModClientError> {
        self.runtime
            .block_on(self.endpoints.resolve(&self.config.server))
            .map_err(Self::endpoint_error)
    }

    /// Sends one request. Any HTTP status is a response; only a failure to get one is an
    /// error. After a connection failure the endpoint is looked up again, so the next
    /// request finds a server that moved ports.
    pub fn request(&self, request: ModHttpRequest) -> Result<ModHttpResponse, ModClientError> {
        let endpoint = self.endpoint()?;
        let result = self.runtime.block_on(self.send(&endpoint, request));

        if matches!(result, Err(ModClientError::Connect(_))) {
            let _ = self
                .runtime
                .block_on(self.endpoints.reresolve(&self.config.server));
        }
        result
    }

    async fn send(
        &self,
        endpoint: &ServerEndpoint,
        request: ModHttpRequest,
    ) -> Result<ModHttpResponse, ModClientError> {
        let method = reqwest::Method::from_bytes(request.method.as_bytes())
            .map_err(|e| ModClientError::Protocol(e.to_string()))?;
        let url = format!("{}{}", endpoint.base_url(), Self::path(&request.path));

        let mut builder = self
            .http
            .request(method, url)
            .bearer_auth(&self.config.access_token);
        if let Some(accept) = &request.accept {
            builder = builder.header(reqwest::header::ACCEPT, accept);
        }
        if let Some(content_type) = &request.content_type {
            builder = builder.header(reqwest::header::CONTENT_TYPE, content_type);
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }

        let response = builder.send().await.map_err(Self::reqwest_error)?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(Self::reqwest_error)?;

        Ok(ModHttpResponse { status, body })
    }

    // A path always starts with exactly one `/`, whatever the caller passed.
    fn path(path: &str) -> String {
        format!("/{}", path.trim_start_matches('/'))
    }

    fn endpoint_error(error: EndpointError) -> ModClientError {
        ModClientError::Resolve(error.to_string())
    }

    fn reqwest_error(error: reqwest::Error) -> ModClientError {
        if error.is_timeout() {
            return ModClientError::Timeout;
        }
        match ModClientError::from_error_chain(&error) {
            ModClientError::Protocol(detail) if error.is_connect() => {
                ModClientError::Connect(detail)
            }
            classified => classified,
        }
    }
}
