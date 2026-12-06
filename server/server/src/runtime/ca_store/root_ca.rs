use common::crypto::MlDsaSigningKey;
use rcgen::Issuer;
use rustls::pki_types::CertificateDer;

use crate::runtime::ca_cert::CaCertificateError;

/// The ML-DSA-87 root of generation 2: its certificate, its key and the moment it was created.
pub struct RootCa {
    certificate_pem: String,
    key_pem: String,
    created_at: i64,
    certificate_der: CertificateDer<'static>,
}

impl RootCa {
    /// Refuses a key whose public key is not the one in the certificate.
    pub fn new(
        certificate_pem: String,
        key_pem: String,
        created_at: i64,
    ) -> Result<Self, CaCertificateError> {
        use x509_parser::prelude::*;

        let key = MlDsaSigningKey::from_pkcs8_pem(&key_pem)?;
        let (_, pem) = x509_parser::pem::parse_x509_pem(certificate_pem.as_bytes())
            .map_err(CaCertificateError::RootCertificatePem)?;
        let (_, certificate) = X509Certificate::from_der(&pem.contents)
            .map_err(CaCertificateError::RootCertificate)?;
        if certificate.public_key().subject_public_key.data.as_ref() != key.public_key_raw() {
            return Err(CaCertificateError::RootKeyMismatch);
        }
        let certificate_der = CertificateDer::from(pem.contents.clone());
        Ok(Self {
            certificate_pem,
            key_pem,
            created_at,
            certificate_der,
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

    pub fn created_at(&self) -> i64 {
        self.created_at
    }

    pub fn signing_key(&self) -> Result<MlDsaSigningKey, CaCertificateError> {
        Ok(MlDsaSigningKey::from_pkcs8_pem(&self.key_pem)?)
    }

    pub fn issuer(&self) -> Result<Issuer<'static, MlDsaSigningKey>, CaCertificateError> {
        Issuer::from_ca_cert_pem(&self.certificate_pem, self.signing_key()?)
            .map_err(CaCertificateError::RootIssuer)
    }
}
