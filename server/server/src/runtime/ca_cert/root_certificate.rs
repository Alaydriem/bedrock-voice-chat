use common::crypto::MlDsaSigningKey;
use rcgen::{BasicConstraints, CertificateParams, DistinguishedName, DnType, IsCa, KeyUsagePurpose};
use time::{Duration, OffsetDateTime};

use super::CaCertificateError;

/// The self-signed ML-DSA-87 root every certificate of the deployment chains to.
pub struct RootCertificate;

impl RootCertificate {
    pub const SUBJECT_CN: &'static str = "Bedrock Voice Chat ML-DSA-87 Root";
    pub const LIFETIME: Duration = Duration::days(3650);
    pub const RENEW_WITHIN: Duration = Duration::days(365);

    // Tolerates clock skew on a first connection.
    const BACKDATE: Duration = Duration::days(3);

    /// The subject of the root, and of the bridge that carries the root's key.
    pub fn distinguished_name() -> DistinguishedName {
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, Self::SUBJECT_CN);
        dn
    }

    /// The certificate parameters of the root: a CA that may issue leaves only, with no names.
    pub fn params(now: OffsetDateTime) -> Result<CertificateParams, CaCertificateError> {
        let mut params = CertificateParams::new(Vec::<String>::new())
            .map_err(CaCertificateError::RootParameters)?;
        params.distinguished_name = Self::distinguished_name();
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        params.not_before = now
            .checked_sub(Self::BACKDATE)
            .ok_or(CaCertificateError::RootNotBeforeUnderflow)?;
        params.not_after = now
            .checked_add(Self::LIFETIME)
            .ok_or(CaCertificateError::RootNotAfterOverflow)?;
        Ok(params)
    }

    /// A fresh root key and its self-signed certificate, as `(certificate_pem, key_pem)`.
    pub fn generate(now: OffsetDateTime) -> Result<(String, String), CaCertificateError> {
        let key = MlDsaSigningKey::generate()?;
        let certificate = Self::sign(&key, now)?;
        Ok((certificate, key.serialize_pkcs8_pem()?))
    }

    /// Self-signs the root again with its existing key. Subject and key are unchanged, so every
    /// certificate already issued under it stays valid.
    pub fn sign(key: &MlDsaSigningKey, now: OffsetDateTime) -> Result<String, CaCertificateError> {
        let certificate = Self::params(now)?
            .self_signed(key)
            .map_err(CaCertificateError::RootSelfSign)?;
        Ok(certificate.pem())
    }

    /// `true` once less than `RENEW_WITHIN` remains, and for a certificate that cannot be read.
    pub fn needs_resign(certificate_pem: &str, now: OffsetDateTime) -> bool {
        use x509_parser::prelude::*;

        let Ok((_, pem)) = x509_parser::pem::parse_x509_pem(certificate_pem.as_bytes()) else {
            return true;
        };
        let Ok((_, certificate)) = X509Certificate::from_der(&pem.contents) else {
            return true;
        };
        certificate.validity().not_after.to_datetime() - now < Self::RENEW_WITHIN
    }
}
