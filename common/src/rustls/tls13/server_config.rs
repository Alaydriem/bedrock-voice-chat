use std::sync::Arc;

use anyhow::Context;
use rustls::RootCertStore;
use rustls::ServerConfig;
use rustls::crypto::aws_lc_rs::Ticketer;
use rustls::pki_types::CertificateDer;
use rustls::server::danger::ClientCertVerifier;
use rustls::server::{NoClientAuth, ResolvesServerCert, WebPkiClientVerifier};
use rustls::version::TLS13;

use super::Tls13Provider;

/// Builds the TLS 1.3 only server configuration shared by every BVC listener.
pub struct Tls13ServerConfig;

impl Tls13ServerConfig {
    /// `client_roots` of `None` asks for no client certificate. `Some` verifies client
    /// certificates against those roots, and an empty list is an error rather than a listener
    /// that checks nothing. ALPN is left empty for the caller.
    pub fn new(
        cert_resolver: Arc<dyn ResolvesServerCert>,
        client_roots: Option<Vec<CertificateDer<'static>>>,
        client_auth_optional: bool,
    ) -> anyhow::Result<ServerConfig> {
        let verifier: Arc<dyn ClientCertVerifier> = match client_roots {
            None => Arc::new(NoClientAuth),
            Some(roots) => Self::client_verifier(roots, client_auth_optional)?,
        };

        Self::new_with_verifier(cert_resolver, verifier)
    }

    /// The same configuration with the caller's own client certificate verifier. ALPN is left
    /// empty for the caller.
    pub fn new_with_verifier(
        cert_resolver: Arc<dyn ResolvesServerCert>,
        client_verifier: Arc<dyn ClientCertVerifier>,
    ) -> anyhow::Result<ServerConfig> {
        let mut config = ServerConfig::builder_with_provider(Tls13Provider::provider())
            .with_protocol_versions(&[&TLS13])?
            .with_client_cert_verifier(client_verifier)
            .with_cert_resolver(cert_resolver);
        config.ignore_client_order = true;
        config.ticketer = Ticketer::new()?;
        Ok(config)
    }

    /// A web PKI verifier over `roots`. An empty list is an error.
    pub(crate) fn client_verifier(
        roots: Vec<CertificateDer<'static>>,
        client_auth_optional: bool,
    ) -> anyhow::Result<Arc<dyn ClientCertVerifier>> {
        let mut store = RootCertStore::empty();
        for root in roots {
            store
                .add(root)
                .context("a client root certificate was not accepted")?;
        }

        let mut verifier =
            WebPkiClientVerifier::builder_with_provider(Arc::new(store), Tls13Provider::provider());
        if client_auth_optional {
            verifier = verifier.allow_unauthenticated();
        }
        verifier
            .build()
            .context("the client certificate verifier could not be built")
    }
}
