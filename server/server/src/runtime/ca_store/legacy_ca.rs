use rcgen::{Issuer, KeyPair};
use rustls::pki_types::CertificateDer;

use crate::runtime::ca_cert::{CaCertificateError, KeyMatch};

/// The P-256 authority of generation 1: the certificate and the key it was issued under.
pub struct LegacyCa {
    certificate_pem: String,
    key_pem: String,
    certificate_der: CertificateDer<'static>,
}

impl LegacyCa {
    /// Refuses a certificate that was not issued under the key.
    pub fn new(certificate_pem: String, key_pem: String) -> Result<Self, CaCertificateError> {
        let keypair =
            KeyPair::from_pem(&key_pem).map_err(CaCertificateError::LegacyKey)?;
        if !KeyMatch::matches(&certificate_pem, &keypair) {
            return Err(CaCertificateError::LegacyKeyMismatch);
        }
        let (_, pem) = x509_parser::pem::parse_x509_pem(certificate_pem.as_bytes())
            .map_err(CaCertificateError::LegacyCertificate)?;
        Ok(Self {
            certificate_pem,
            key_pem,
            certificate_der: CertificateDer::from(pem.contents),
        })
    }

    pub fn certificate_pem(&self) -> &str {
        &self.certificate_pem
    }

    pub fn key_pem(&self) -> &str {
        &self.key_pem
    }

    pub fn certificate_der(&self) -> CertificateDer<'static> {
        self.certificate_der.clone()
    }

    pub fn issuer(&self) -> Result<Issuer<'static, KeyPair>, CaCertificateError> {
        let keypair =
            KeyPair::from_pem(&self.key_pem).map_err(CaCertificateError::LegacyKey)?;
        Issuer::from_ca_cert_pem(&self.certificate_pem, keypair)
            .map_err(CaCertificateError::LegacyIssuer)
    }
}
