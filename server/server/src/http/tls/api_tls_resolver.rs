use std::sync::Arc;

use arc_swap::ArcSwap;
use common::rustls::{Tls13Provider, Tls13ServerConfig};
use rocket::tls::ClientHello;
use rocket::{Build, Rocket};
use rustls::ServerConfig;
use rustls::crypto::aws_lc_rs::Ticketer;
use rustls::server::ResolvesServerCert;
use rustls::server::danger::ClientCertVerifier;
use rustls::version::{TLS12, TLS13};

use crate::config::Tls;
use crate::stream::session::ws::ReloadableCertResolver;

/// Serves the one BVC TLS configuration to every handshake on the API listener, whatever
/// server name the client asks for.
pub struct ApiTlsResolver {
    config: ArcSwap<ServerConfig>,
}

impl ApiTlsResolver {
    pub fn new(config: Arc<ServerConfig>) -> Self {
        Self {
            config: ArcSwap::new(config),
        }
    }

    pub fn new_shared(config: Arc<ServerConfig>) -> Arc<Self> {
        Arc::new(Self::new(config))
    }

    /// The next handshake uses `config`. Handshakes already under way keep the one they began with.
    pub fn replace(&self, config: Arc<ServerConfig>) {
        self.config.store(config);
    }

    /// Rocket's TLS listener reads this managed state at bind, and serves what it resolves.
    pub fn attach(self: &Arc<Self>, rocket: Rocket<Build>) -> Rocket<Build> {
        rocket.manage(self.clone() as Arc<dyn rocket::tls::Resolver>)
    }

    /// TLS 1.3 only, with optional client certificates verified by `client_verifier`.
    pub fn api_config(
        certificates: Arc<dyn ResolvesServerCert>,
        client_verifier: Arc<dyn ClientCertVerifier>,
    ) -> anyhow::Result<ServerConfig> {
        let mut config = Tls13ServerConfig::new_with_verifier(certificates, client_verifier)?;
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(config)
    }

    /// TLS 1.3 and TLS 1.2, for clients that cannot speak 1.3 (Bedrock Dedicated Server).
    /// No client certificate is requested.
    pub fn bds_config(certificates: Arc<dyn ResolvesServerCert>) -> anyhow::Result<ServerConfig> {
        let mut config = ServerConfig::builder_with_provider(Tls13Provider::with_tls12())
            .with_protocol_versions(&[&TLS13, &TLS12])?
            .with_no_client_auth()
            .with_cert_resolver(certificates);
        config.ignore_client_order = true;
        config.ticketer = Ticketer::new()?;
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(config)
    }

    pub fn load_api_config(
        tls: &Tls,
        client_verifier: Arc<dyn ClientCertVerifier>,
    ) -> anyhow::Result<ServerConfig> {
        let certificates = ReloadableCertResolver::load(&tls.certificate, &tls.key)?;

        Self::api_config(certificates, client_verifier)
    }

    pub fn load_bds_config(tls: &Tls) -> anyhow::Result<ServerConfig> {
        let certificates = ReloadableCertResolver::load(&tls.certificate, &tls.key)?;

        Self::bds_config(certificates)
    }
}

#[rocket::async_trait]
impl rocket::tls::Resolver for ApiTlsResolver {
    async fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<ServerConfig>> {
        Some(self.config.load_full())
    }
}
