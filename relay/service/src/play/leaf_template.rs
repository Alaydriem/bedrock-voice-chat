use common::crypto::CertificateRequest;
use rcgen::{
    CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa, KeyUsagePurpose,
    SanType, SerialNumber,
};
use time::OffsetDateTime;

use super::error::PlayError;

// The shape of every play leaf, whoever signs it.
pub struct PlayLeafTemplate;

impl PlayLeafTemplate {
    pub const LIFETIME: time::Duration = time::Duration::hours(360);

    // The leaf takes its names and key from the request. It never outlives `issuer_not_after`.
    pub fn params(
        request: &CertificateRequest,
        fqdn: &str,
        now: OffsetDateTime,
        issuer_not_after: Option<OffsetDateTime>,
    ) -> Result<CertificateParams, PlayError> {
        let mut serial = [0u8; 20];
        getrandom::fill(&mut serial)
            .map_err(|e| PlayError::Signer(format!("drawing a serial number: {e}")))?;
        serial[0] &= 0x7f;

        let mut subject = DistinguishedName::new();
        subject.push(DnType::CommonName, fqdn);

        let mut subject_alt_names = Vec::new();
        for name in request.dns_names() {
            let name = name
                .clone()
                .try_into()
                .map_err(|e| PlayError::CsrRejected(format!("an unusable name: {e}")))?;
            subject_alt_names.push(SanType::DnsName(name));
        }

        let mut not_after = now + Self::LIFETIME;
        if let Some(limit) = issuer_not_after {
            not_after = not_after.min(limit);
        }

        let mut params = CertificateParams::default();
        params.serial_number = Some(SerialNumber::from_slice(&serial));
        params.distinguished_name = subject;
        params.subject_alt_names = subject_alt_names;
        params.not_before = now;
        params.not_after = not_after;
        params.is_ca = IsCa::NoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params.use_authority_key_identifier_extension = true;

        Ok(params)
    }
}
