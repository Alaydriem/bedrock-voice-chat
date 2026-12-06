use anyhow::{Result, anyhow};
use common::crypto::{MlDsaSigningKey, X509SignatureVerifier};
use rcgen::{
    CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
    KeyUsagePurpose, PKCS_ML_DSA_87,
};
use time::{Duration, OffsetDateTime};

use super::SanKeySet;
use crate::runtime::ca_store::RootCa;

/// The ML-DSA-87 certificate the API, QUIC and WebSocket listeners present, issued by the root.
pub struct ServerCertificate;

impl ServerCertificate {
    pub const SUBJECT_CN: &'static str = "Bedrock Voice Chat Server";
    pub const LIFETIME: Duration = Duration::days(90);
    pub const RENEWAL_WINDOW: Duration = Duration::days(30);

    // Tolerates clock skew on a first connection.
    const BACKDATE: Duration = Duration::days(3);

    /// A fresh key and a certificate for `san_strings`, as `(certificate_pem, key_pem)`.
    pub fn issue(
        root: &RootCa,
        san_strings: &[String],
        now: OffsetDateTime,
    ) -> Result<(String, String)> {
        let mut params = CertificateParams::new(san_strings.to_vec())
            .map_err(|e| anyhow!("invalid SAN entry: {e}"))?;
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, Self::SUBJECT_CN);
        params.distinguished_name = dn;
        params.is_ca = IsCa::NoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params.use_authority_key_identifier_extension = true;
        params.not_before = now
            .checked_sub(Self::BACKDATE)
            .ok_or_else(|| anyhow!("server not_before underflow"))?;
        params.not_after = now
            .checked_add(Self::LIFETIME)
            .ok_or_else(|| anyhow!("server not_after overflow"))?;

        let pair = KeyPair::generate_for(&PKCS_ML_DSA_87)
            .map_err(|e| anyhow!("generating the server key: {e}"))?;
        let issuer = root.issuer()?;
        let certificate = params
            .signed_by(&pair, &issuer)
            .map_err(|e| anyhow!("signing the server certificate: {e}"))?;
        Ok((certificate.pem(), pair.serialize_pem()))
    }

    /// `true` when the certificate cannot be read, names a different SAN set, is inside the
    /// renewal window, was not signed by `root`, or does not belong to `key_pem`.
    pub fn needs_reissue(
        certificate_pem: &str,
        key_pem: &str,
        root: &RootCa,
        san_strings: &[String],
        now: OffsetDateTime,
    ) -> bool {
        !Self::is_current(certificate_pem, key_pem, root, san_strings, now).unwrap_or(false)
    }

    fn is_current(
        certificate_pem: &str,
        key_pem: &str,
        root: &RootCa,
        san_strings: &[String],
        now: OffsetDateTime,
    ) -> Result<bool> {
        use x509_parser::prelude::*;

        let (_, pem) = x509_parser::pem::parse_x509_pem(certificate_pem.as_bytes())
            .map_err(|e| anyhow!("parsing the server certificate PEM: {e}"))?;
        let (_, certificate) = X509Certificate::from_der(&pem.contents)
            .map_err(|e| anyhow!("parsing the server certificate: {e}"))?;

        if SanKeySet::from_certificate_pem(certificate_pem)? != SanKeySet::from_strings(san_strings)?
        {
            return Ok(false);
        }
        if certificate.validity().not_after.to_datetime() - now < Self::RENEWAL_WINDOW {
            return Ok(false);
        }

        let root_der = root.certificate_der();
        let (_, root_certificate) = X509Certificate::from_der(root_der.as_ref())
            .map_err(|e| anyhow!("parsing the root certificate: {e}"))?;
        if X509SignatureVerifier::verify_certificate(&certificate, root_certificate.public_key())
            .is_err()
        {
            return Ok(false);
        }

        let key = MlDsaSigningKey::from_pkcs8_pem(key_pem)?;
        Ok(certificate.public_key().subject_public_key.data.as_ref() == key.public_key_raw())
    }
}
