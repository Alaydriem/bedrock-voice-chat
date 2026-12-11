use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DnType, GeneralSubtree, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, NameConstraints,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

/// A certificate chain and the key for its leaf, as a listener serves them.
pub struct ServedIdentity {
    pub chain: Vec<CertificateDer<'static>>,
    pub key: PrivateKeyDer<'static>,
}

/// A test certificate authority: a play root name-constrained as production's is, or an
/// unrelated root standing in for one the client does not trust.
pub struct TestCa {
    root: CertificateDer<'static>,
    issuer: Issuer<'static, KeyPair>,
}

impl TestCa {
    pub fn play_root() -> Self {
        Self::build("BVC Test Play Root", true)
    }

    pub fn unrelated_root() -> Self {
        Self::build("Unrelated Test Root", false)
    }

    pub fn root(&self) -> CertificateDer<'static> {
        self.root.clone()
    }

    pub fn leaf(&self, names: &[&str]) -> ServedIdentity {
        self.sign(Self::leaf_params(names))
    }

    pub fn expired_leaf(&self, names: &[&str]) -> ServedIdentity {
        let mut params = Self::leaf_params(names);
        params.not_before = rcgen::date_time_ymd(2020, 1, 1);
        params.not_after = rcgen::date_time_ymd(2021, 1, 1);
        self.sign(params)
    }

    fn leaf_params(names: &[&str]) -> CertificateParams {
        CertificateParams::new(names.iter().map(|name| name.to_string()).collect::<Vec<_>>())
            .expect("valid leaf names")
    }

    fn sign(&self, params: CertificateParams) -> ServedIdentity {
        let key = KeyPair::generate().expect("a leaf key");
        let leaf = params
            .signed_by(&key, &self.issuer)
            .expect("a signed leaf")
            .der()
            .clone();

        ServedIdentity {
            chain: vec![leaf],
            key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        }
    }

    fn build(common_name: &str, constrained: bool) -> Self {
        let mut params = CertificateParams::default();
        params
            .distinguished_name
            .push(DnType::CommonName, common_name);
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        if constrained {
            params.name_constraints = Some(NameConstraints {
                permitted_subtrees: vec![GeneralSubtree::DnsName("play.bedrockvc.stream".into())],
                excluded_subtrees: vec![
                    GeneralSubtree::IpAddress(CidrSubnet::V4([0; 4], [0; 4])),
                    GeneralSubtree::IpAddress(CidrSubnet::V6([0; 16], [0; 16])),
                ],
            });
        }

        let key = KeyPair::generate().expect("a root key");
        let root = params.self_signed(&key).expect("a root").der().clone();

        Self {
            root,
            issuer: Issuer::new(params, key),
        }
    }
}
