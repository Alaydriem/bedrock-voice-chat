use std::sync::Arc;

use arc_swap::ArcSwap;
use rustls::client::danger::HandshakeSignatureValid;
use rustls::pki_types::{CertificateDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};

use super::Tls13ServerConfig;

/// A client certificate verifier whose trusted roots can change while connections are
/// accepted. A handshake that starts after `replace_roots` sees the new roots.
#[derive(Debug)]
pub struct SwappableClientVerifier {
    client_auth_optional: bool,
    inner: ArcSwap<Arc<dyn ClientCertVerifier>>,
}

impl SwappableClientVerifier {
    pub fn new(
        roots: Vec<CertificateDer<'static>>,
        client_auth_optional: bool,
    ) -> anyhow::Result<Self> {
        let verifier = Tls13ServerConfig::client_verifier(roots, client_auth_optional)?;
        Ok(Self {
            client_auth_optional,
            inner: ArcSwap::from_pointee(verifier),
        })
    }

    pub fn new_shared(
        roots: Vec<CertificateDer<'static>>,
        client_auth_optional: bool,
    ) -> anyhow::Result<Arc<Self>> {
        Ok(Arc::new(Self::new(roots, client_auth_optional)?))
    }

    /// Builds the new verifier first. A failure leaves the current roots in place.
    pub fn replace_roots(&self, roots: Vec<CertificateDer<'static>>) -> anyhow::Result<()> {
        let verifier = Tls13ServerConfig::client_verifier(roots, self.client_auth_optional)?;
        self.inner.store(Arc::new(verifier));
        Ok(())
    }
}

impl ClientCertVerifier for SwappableClientVerifier {
    fn offer_client_auth(&self) -> bool {
        self.inner.load().offer_client_auth()
    }

    fn client_auth_mandatory(&self) -> bool {
        self.inner.load().client_auth_mandatory()
    }

    // A hint list would have to borrow from the swapped value. An empty list tells a client
    // to send its certificate if it has one.
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        self.inner
            .load()
            .verify_client_cert(end_entity, intermediates, now)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.load().verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.load().verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.load().supported_verify_schemes()
    }

    fn requires_raw_public_keys(&self) -> bool {
        self.inner.load().requires_raw_public_keys()
    }
}
