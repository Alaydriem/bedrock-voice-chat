use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

/// A player certificate and key, in the forms a TLS client and the session code read.
pub struct BridgePlayer {
    pub name: String,
    pub certificate_pem: String,
    pub key_pem: String,
}

impl BridgePlayer {
    pub fn new(name: &str, certificate_pem: String, key_pem: String) -> Self {
        Self {
            name: name.to_string(),
            certificate_pem,
            key_pem,
        }
    }

    pub fn chain(&self) -> Vec<CertificateDer<'static>> {
        CertificateDer::pem_slice_iter(self.certificate_pem.as_bytes())
            .collect::<Result<_, _>>()
            .expect("the player certificate")
    }

    pub fn key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::from_pem_slice(self.key_pem.as_bytes()).expect("the player key")
    }
}
