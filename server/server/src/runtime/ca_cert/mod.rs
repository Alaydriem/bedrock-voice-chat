//! Certificate authority material for the server.
//!
//! The ML-DSA-87 root is the trust anchor and issues the server certificate and every player
//! certificate. The P-256 authority of earlier releases is kept for the bridge window only: its
//! certificate is re-signed with its existing key so a client that trusts only that authority
//! still builds the server chain through the bridge certificate.

mod bridge_certificate;
mod bridge_schedule;
mod error;
mod key_match;
mod root_certificate;
mod san_key_set;
mod server_certificate;

pub use bridge_certificate::BridgeCertificate;
pub use bridge_schedule::BridgeSchedule;
pub use error::CaCertificateError;
pub use key_match::KeyMatch;
pub use root_certificate::RootCertificate;
pub use san_key_set::SanKeySet;
pub use server_certificate::ServerCertificate;

use rcgen::{
    CertificateParams, DistinguishedName, ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose,
};
use time::{Duration, OffsetDateTime};

const CA_SUBJECT_CN: &str = "Bedrock Voice Chat";

/// Signs the P-256 legacy authority certificate.
pub struct CaCertManager;

impl CaCertManager {
    // Re-sign once the certificate is inside this window of its expiry.
    const RENEWAL_WINDOW: Duration = Duration::days(30);

    fn is_expiring_at(cert_pem: &str, now: OffsetDateTime) -> bool {
        use x509_parser::prelude::*;

        let Ok((_, parsed_pem)) = x509_parser::pem::parse_x509_pem(cert_pem.as_bytes()) else {
            return true;
        };
        let Ok((_, cert)) = X509Certificate::from_der(&parsed_pem.contents) else {
            return true;
        };
        cert.validity().not_after.to_datetime() - now < Self::RENEWAL_WINDOW
    }

    /// Re-signs the legacy certificate with its existing key. `Some(new_pem)` when the
    /// certificate is inside its renewal window or was not issued by the key, otherwise `None`.
    pub fn resign_legacy(
        certificate_pem: &str,
        key_pem: &str,
        san_strings: &[String],
        now: OffsetDateTime,
    ) -> Result<Option<String>, CaCertificateError> {
        let keypair =
            KeyPair::from_pem(key_pem).map_err(CaCertificateError::LegacyKey)?;
        if KeyMatch::matches(certificate_pem, &keypair)
            && !Self::is_expiring_at(certificate_pem, now)
        {
            return Ok(None);
        }
        Self::sign_ca_cert_at(&keypair, san_strings, now).map(Some)
    }

    /// Self-sign a CA cert with `keypair`, embedding `san_strings` and the fixed
    /// Subject DN, key usage, and extended key usage the legacy authority has always used.
    /// Validity starts 3 days in the past to tolerate clock skew and runs for 90 days.
    fn sign_ca_cert_at(
        keypair: &KeyPair,
        san_strings: &[String],
        now: OffsetDateTime,
    ) -> Result<String, CaCertificateError> {
        let mut params = CertificateParams::new(san_strings.to_vec())
            .map_err(CaCertificateError::SanEntry)?;
        let mut dn = DistinguishedName::new();
        dn.push(rcgen::DnType::CommonName, CA_SUBJECT_CN);
        params.distinguished_name = dn;
        params.is_ca = IsCa::NoCa;
        params.use_authority_key_identifier_extension = true;
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ClientAuth,
            ExtendedKeyUsagePurpose::ServerAuth,
        ];
        params.not_before = now
            .checked_sub(Duration::days(3))
            .ok_or(CaCertificateError::NotBeforeUnderflow)?;
        params.not_after = now
            .checked_add(Duration::days(90))
            .ok_or(CaCertificateError::NotAfterOverflow)?;
        let cert = params
            .self_signed(keypair)
            .map_err(CaCertificateError::SelfSignCa)?;
        Ok(cert.pem())
    }
}
