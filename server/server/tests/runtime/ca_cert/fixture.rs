use bvc_server_lib::runtime::ca_cert::RootCertificate;
use bvc_server_lib::runtime::ca_store::{LegacyCa, RootCa};
use rcgen::{
    CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
    KeyUsagePurpose,
};
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use time::{Duration, OffsetDateTime};

/// A legacy P-256 authority and an ML-DSA-87 root, made the way the product makes them.
pub struct Authorities {
    pub legacy: LegacyCa,
    pub root: RootCa,
    pub now: OffsetDateTime,
}

impl Authorities {
    pub fn new() -> Self {
        let now = OffsetDateTime::now_utc();

        let legacy_key = KeyPair::generate().expect("legacy key");
        let mut params = CertificateParams::new(vec!["localhost".to_string()]).expect("sans");
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, "Bedrock Voice Chat");
        params.distinguished_name = dn;
        params.is_ca = IsCa::NoCa;
        params.use_authority_key_identifier_extension = true;
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ClientAuth,
            ExtendedKeyUsagePurpose::ServerAuth,
        ];
        params.not_before = now - Duration::days(3);
        params.not_after = now + Duration::days(90);
        let legacy_pem = params.self_signed(&legacy_key).expect("legacy cert").pem();
        let legacy = LegacyCa::new(legacy_pem, legacy_key.serialize_pem()).expect("legacy ca");

        let (root_pem, root_key) = RootCertificate::generate(now).expect("root");
        let root = RootCa::new(root_pem, root_key, now.unix_timestamp()).expect("root ca");

        Self { legacy, root, now }
    }

    pub fn der(pem: &str) -> CertificateDer<'static> {
        CertificateDer::from_pem_slice(pem.as_bytes()).expect("a certificate in the PEM")
    }
}
