use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine;
use common::crypto::MlDsaSigningKey;
use common::rustls::PlayZoneVerifier;
use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DnType, GeneralSubtree, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, NameConstraints,
};
use rustls::RootCertStore;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};

enum TestIssuer {
    Classical(Issuer<'static, KeyPair>),
    MlDsa(Issuer<'static, MlDsaSigningKey>),
}

/// A verifier that accepts every chain, so a test can show a later check decides.
#[derive(Debug)]
struct AcceptAll;

impl ServerCertVerifier for AcceptAll {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::aws_lc_rs::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// A throwaway root that signs leaves directly.
pub struct TestPki {
    root: CertificateDer<'static>,
    issuer: TestIssuer,
}

impl TestPki {
    /// A self-signed ML-DSA-87 root with no name constraints.
    pub fn ml_dsa_unconstrained_root(common_name: &str) -> Self {
        let mut params = CertificateParams::default();
        params
            .distinguished_name
            .push(DnType::CommonName, common_name);
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        let key = MlDsaSigningKey::generate().unwrap();
        let root = params.self_signed(&key).unwrap().der().clone();

        Self {
            root,
            issuer: TestIssuer::MlDsa(Issuer::new(params, key)),
        }
    }

    /// A self-signed ECDSA P-521 root: a signature algorithm the fallback can verify and
    /// the verifier's own signature check cannot.
    pub fn p521_unconstrained_root(common_name: &str) -> Self {
        let mut params = CertificateParams::default();
        params
            .distinguished_name
            .push(DnType::CommonName, common_name);
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P521_SHA512).unwrap();
        let root = params.self_signed(&key).unwrap().der().clone();

        Self {
            root,
            issuer: TestIssuer::Classical(Issuer::new(params, key)),
        }
    }

    /// A verifier that accepts every chain.
    pub fn accept_all_fallback() -> Arc<dyn ServerCertVerifier> {
        Arc::new(AcceptAll)
    }

    /// A root name-constrained as the production play root is: permitted DNS subtree
    /// `play.bedrockvc.stream`, every IP range excluded.
    pub fn play_root(common_name: &str) -> Self {
        Self::build(common_name, true)
    }

    /// A root with no name constraints, standing in for a public root or for a play root
    /// that was issued wrongly.
    pub fn unconstrained_root(common_name: &str) -> Self {
        Self::build(common_name, false)
    }

    /// An intermediate CA signed by this one; `constrained` gives it the production
    /// name constraints. Its leaves chain to this root through it; `root()` on the result is the
    /// intermediate certificate, which a verifier receives as an intermediate.
    pub fn intermediate(&self, common_name: &str, constrained: bool) -> Self {
        let (params, key) = Self::ca_params(common_name, constrained);
        let der = self.sign(params.clone(), &key);

        Self {
            root: der,
            issuer: TestIssuer::Classical(Issuer::new(params, key)),
        }
    }

    fn ca_params(common_name: &str, constrained: bool) -> (CertificateParams, KeyPair) {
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

        (params, KeyPair::generate().unwrap())
    }

    fn build(common_name: &str, constrained: bool) -> Self {
        let (params, key) = Self::ca_params(common_name, constrained);
        let root = params.self_signed(&key).unwrap().der().clone();

        Self {
            root,
            issuer: TestIssuer::Classical(Issuer::new(params, key)),
        }
    }

    fn sign(&self, params: CertificateParams, key: &KeyPair) -> CertificateDer<'static> {
        match &self.issuer {
            TestIssuer::Classical(issuer) => params.signed_by(key, issuer),
            TestIssuer::MlDsa(issuer) => params.signed_by(key, issuer),
        }
        .unwrap()
        .der()
        .clone()
    }

    pub fn root(&self) -> CertificateDer<'static> {
        self.root.clone()
    }

    /// The root as a PEM document.
    pub fn root_pem(&self) -> String {
        let body = base64::engine::general_purpose::STANDARD.encode(self.root.as_ref());
        let lines = body
            .as_bytes()
            .chunks(64)
            .map(|line| std::str::from_utf8(line).unwrap())
            .collect::<Vec<_>>()
            .join("\n");

        format!("-----BEGIN CERTIFICATE-----\n{lines}\n-----END CERTIFICATE-----\n")
    }

    /// A leaf whose SANs are exactly `names`; an entry that parses as an IP address
    /// becomes an IP SAN.
    pub fn leaf(&self, names: &[&str]) -> CertificateDer<'static> {
        let params =
            CertificateParams::new(names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
                .unwrap();
        let key = KeyPair::generate().unwrap();

        self.sign(params, &key)
    }

    /// An ordinary verifier that trusts exactly `roots`.
    pub fn fallback_trusting(roots: Vec<CertificateDer<'static>>) -> Arc<dyn ServerCertVerifier> {
        let mut store = RootCertStore::empty();
        for root in roots {
            store.add(root).unwrap();
        }
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());

        WebPkiServerVerifier::builder_with_provider(Arc::new(store), provider)
            .build()
            .unwrap()
    }

    pub fn verifier(
        play_roots: Vec<CertificateDer<'static>>,
        fallback: Arc<dyn ServerCertVerifier>,
    ) -> PlayZoneVerifier {
        PlayZoneVerifier::new(play_roots, fallback).unwrap()
    }

    pub fn verify(
        verifier: &PlayZoneVerifier,
        leaf: &CertificateDer<'_>,
        name: &str,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Self::verify_via(verifier, leaf, &[], name)
    }

    /// Verifies a leaf with no intermediates through any verifier, discarding the success value.
    pub fn verify_any(
        verifier: &dyn ServerCertVerifier,
        leaf: &CertificateDer<'_>,
        name: &str,
    ) -> Result<(), rustls::Error> {
        verifier
            .verify_server_cert(
                leaf,
                &[],
                &ServerName::try_from(name).unwrap(),
                &[],
                UnixTime::now(),
            )
            .map(|_| ())
    }

    /// Writes `contents` to a file in the temp directory that is unique to this process and
    /// `tag`, and returns its path.
    pub fn bundle_file(tag: &str, contents: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "bvc-dev-trust-roots-{}-{tag}.pem",
            std::process::id()
        ));
        std::fs::write(&path, contents).unwrap();
        path
    }

    pub fn verify_via(
        verifier: &PlayZoneVerifier,
        leaf: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &str,
    ) -> Result<ServerCertVerified, rustls::Error> {
        verifier.verify_server_cert(
            leaf,
            intermediates,
            &ServerName::try_from(name).unwrap(),
            &[],
            UnixTime::now(),
        )
    }
}
