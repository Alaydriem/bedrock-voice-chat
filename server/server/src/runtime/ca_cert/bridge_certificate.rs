use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyUsagePurpose};
use time::{Duration, OffsetDateTime};

use super::{BridgeSchedule, CaCertificateError, RootCertificate};
use crate::runtime::ca_store::{LegacyCa, RootCa};

/// The root's subject and public key, certified by the legacy P-256 authority. A client that
/// trusts only the legacy authority builds the server chain through it.
pub struct BridgeCertificate;

impl BridgeCertificate {
    // Tolerates clock skew on a first connection.
    const BACKDATE: Duration = Duration::days(3);

    pub fn issue(
        legacy: &LegacyCa,
        root: &RootCa,
        now: OffsetDateTime,
    ) -> Result<String, CaCertificateError> {
        let mut params = CertificateParams::new(Vec::<String>::new())
            .map_err(CaCertificateError::BridgeParameters)?;
        params.distinguished_name = RootCertificate::distinguished_name();
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        params.use_authority_key_identifier_extension = true;
        params.not_before = now
            .checked_sub(Self::BACKDATE)
            .ok_or(CaCertificateError::BridgeNotBeforeUnderflow)?;
        params.not_after = BridgeSchedule::bridge_not_after(root.created_at());

        let root_key = root.signing_key()?;
        let issuer = legacy.issuer()?;
        let certificate = params
            .signed_by(&root_key, &issuer)
            .map_err(CaCertificateError::BridgeSign)?;
        Ok(certificate.pem())
    }
}
