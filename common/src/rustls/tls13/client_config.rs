use std::sync::Arc;

use rustls::ClientConfig;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::version::TLS13;

use super::Tls13Provider;

/// Builds the TLS 1.3 only client configuration shared by every BVC client.
pub struct Tls13ClientConfig;

impl Tls13ClientConfig {
    /// The caller supplies the server verifier and, optionally, a client identity. ALPN, SNI
    /// and fragment size stay with the caller.
    pub fn new(
        verifier: Arc<dyn ServerCertVerifier>,
        client_auth: Option<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>)>,
    ) -> anyhow::Result<ClientConfig> {
        let builder = ClientConfig::builder_with_provider(Tls13Provider::provider())
            .with_protocol_versions(&[&TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(verifier);

        Ok(match client_auth {
            Some((chain, key)) => builder.with_client_auth_cert(chain, key)?,
            None => builder.with_no_client_auth(),
        })
    }
}
