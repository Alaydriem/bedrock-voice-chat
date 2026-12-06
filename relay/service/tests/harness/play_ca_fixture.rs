use common::crypto::MlDsaSigningKey;
use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DistinguishedName, DnType, GeneralSubtree,
    Issuer, IsCa, KeyUsagePurpose, NameConstraints,
};
use rustls::pki_types::CertificateDer;
use time::{Duration, OffsetDateTime};

// An ML-DSA-87 root and intermediate shaped like the production ones: name-constrained to
// the play zone, the root with `pathlen:1` and the intermediate with `pathlen:0`.
pub struct PlayCaFixture {
    root_der: CertificateDer<'static>,
    intermediate_der: CertificateDer<'static>,
    intermediate_key_pem: String,
}

impl PlayCaFixture {
    pub fn new() -> Self {
        Self::with_intermediate(|_| {})
    }

    // `adjust` changes the intermediate's parameters before the root signs them.
    pub fn with_intermediate(adjust: impl FnOnce(&mut CertificateParams)) -> Self {
        let now = OffsetDateTime::now_utc();

        let root_key = MlDsaSigningKey::generate().expect("a root key generates");
        let mut root = CertificateParams::default();
        root.distinguished_name = Self::name("BVC Play Root CA (TEST)");
        root.is_ca = IsCa::Ca(BasicConstraints::Constrained(1));
        root.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        root.name_constraints = Some(Self::constraints());
        root.not_before = now - Duration::days(1);
        root.not_after = now + Duration::days(3650);
        let root_der = root
            .self_signed(&root_key)
            .expect("the root signs")
            .der()
            .clone();
        let root_issuer = Issuer::new(root, root_key);

        let intermediate_key = MlDsaSigningKey::generate().expect("an intermediate key generates");
        let mut intermediate = CertificateParams::default();
        intermediate.distinguished_name = Self::name("BVC Play Intermediate CA (TEST)");
        intermediate.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        intermediate.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        intermediate.name_constraints = Some(Self::constraints());
        intermediate.not_before = now - Duration::days(1);
        intermediate.not_after = now + Duration::days(90);
        adjust(&mut intermediate);
        let intermediate_der = intermediate
            .signed_by(&intermediate_key, &root_issuer)
            .expect("the intermediate signs")
            .der()
            .clone();

        Self {
            root_der,
            intermediate_der,
            intermediate_key_pem: intermediate_key
                .serialize_pkcs8_pem()
                .expect("the intermediate key exports"),
        }
    }

    pub fn root_der(&self) -> CertificateDer<'static> {
        self.root_der.clone()
    }

    pub fn root_pem(&self) -> String {
        Self::pem(&self.root_der)
    }

    pub fn intermediate_pem(&self) -> String {
        Self::pem(&self.intermediate_der)
    }

    pub fn intermediate_der(&self) -> CertificateDer<'static> {
        self.intermediate_der.clone()
    }

    pub fn intermediate_key_pem(&self) -> String {
        self.intermediate_key_pem.clone()
    }

    fn name(common_name: &str) -> DistinguishedName {
        let mut name = DistinguishedName::new();
        name.push(DnType::CommonName, common_name);
        name
    }

    fn constraints() -> NameConstraints {
        NameConstraints {
            permitted_subtrees: vec![GeneralSubtree::DnsName("play.bedrockvc.stream".to_string())],
            excluded_subtrees: vec![
                GeneralSubtree::IpAddress(CidrSubnet::V4([0; 4], [0; 4])),
                GeneralSubtree::IpAddress(CidrSubnet::V6([0; 16], [0; 16])),
            ],
        }
    }

    fn pem(der: &CertificateDer<'_>) -> String {
        use base64::Engine;

        let encoded = base64::engine::general_purpose::STANDARD.encode(der.as_ref());
        let mut pem = String::from("-----BEGIN CERTIFICATE-----\n");
        for line in encoded.as_bytes().chunks(64) {
            pem.push_str(std::str::from_utf8(line).expect("ASCII"));
            pem.push('\n');
        }
        pem.push_str("-----END CERTIFICATE-----\n");
        pem
    }
}
