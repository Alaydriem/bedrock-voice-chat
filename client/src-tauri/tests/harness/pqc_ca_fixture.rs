use std::path::Path;

use common::crypto::MlDsaSigningKey;
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa,
    Issuer, KeyPair, KeyUsagePurpose, PKCS_ML_DSA_87, SanType,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use time::{Duration, OffsetDateTime};

/// A legacy P-256 authority, an ML-DSA-87 root, the P-256 bridge that links them, and one
/// server and two player identities, made with the parameters the product uses.
pub struct PqcCaFixture {
    pub legacy_ca: String,
    pub legacy_key: String,
    pub root: String,
    pub root_key: String,
    pub bridge: String,
    pub server_cert: String,
    pub server_key: String,
    pub player_mldsa_cert: String,
    pub player_mldsa_key: String,
    pub player_p256_cert: String,
    pub player_p256_key: String,
}

impl PqcCaFixture {
    const LEGACY_CN: &'static str = "Bedrock Voice Chat";
    const ROOT_CN: &'static str = "Bedrock Voice Chat ML-DSA-87 Root";
    const PLAYER_CN: &'static str = "minecraft:compat";

    pub fn new(sans: &[&str]) -> Self {
        let san_strings: Vec<String> = sans.iter().map(|s| s.to_string()).collect();
        let now = OffsetDateTime::now_utc();

        // Legacy CA: the parameters the previous release signs its CA certificate with.
        let legacy_key = KeyPair::generate().expect("legacy key");
        let mut legacy_params = CertificateParams::new(san_strings.clone()).expect("legacy sans");
        legacy_params.distinguished_name = Self::name(Self::LEGACY_CN);
        legacy_params.is_ca = IsCa::NoCa;
        legacy_params.use_authority_key_identifier_extension = true;
        legacy_params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        legacy_params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ClientAuth,
            ExtendedKeyUsagePurpose::ServerAuth,
        ];
        legacy_params.not_before = now - Duration::days(3);
        legacy_params.not_after = now + Duration::days(90);
        let legacy_cert = legacy_params
            .self_signed(&legacy_key)
            .expect("legacy certificate");
        let legacy_ca = legacy_cert.pem();
        let legacy_key_pem = legacy_key.serialize_pem();
        let legacy_issuer = Issuer::new(legacy_params, legacy_key);

        // Root: ML-DSA-87, self-signed through the product's signing key.
        let root_pair = KeyPair::generate_for(&PKCS_ML_DSA_87).expect("root key");
        let root_key = root_pair.serialize_pem();
        let mut root_params = CertificateParams::new(Vec::<String>::new()).expect("root params");
        root_params.distinguished_name = Self::name(Self::ROOT_CN);
        root_params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        root_params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        root_params.not_before = now - Duration::days(3);
        root_params.not_after = now + Duration::days(3650);
        let root_signer = MlDsaSigningKey::from_pkcs8_pem(&root_key).expect("root signer");
        let root_cert = root_params.self_signed(&root_signer).expect("root certificate");
        let root = root_cert.pem();

        // Bridge: the root's name and key, signed by the legacy key.
        let bridge_cert = root_params
            .signed_by(&root_signer, &legacy_issuer)
            .expect("bridge certificate");
        let bridge = bridge_cert.pem();

        let root_issuer = Issuer::new(
            root_params,
            MlDsaSigningKey::from_pkcs8_pem(&root_key).expect("root issuer key"),
        );

        // Server certificate: ML-DSA-87, serverAuth, signed by the root.
        let server_pair = KeyPair::generate_for(&PKCS_ML_DSA_87).expect("server key");
        let mut server_params = CertificateParams::new(san_strings).expect("server sans");
        server_params.distinguished_name = Self::name("Bedrock Voice Chat Server");
        server_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        server_params.not_before = now - Duration::days(3);
        server_params.not_after = now + Duration::days(90);
        let server_cert = server_params
            .signed_by(&server_pair, &root_issuer)
            .expect("server certificate")
            .pem();
        let server_key = server_pair.serialize_pem();

        // Players: the parameters the previous release signs player certificates with.
        let player_mldsa_pair = KeyPair::generate_for(&PKCS_ML_DSA_87).expect("player key");
        let player_mldsa_cert = Self::player_params(now)
            .signed_by(&player_mldsa_pair, &root_issuer)
            .expect("ML-DSA player certificate")
            .pem();
        let player_mldsa_key = player_mldsa_pair.serialize_pem();

        let player_p256_pair = KeyPair::generate().expect("player key");
        let player_p256_cert = Self::player_params(now)
            .signed_by(&player_p256_pair, &legacy_issuer)
            .expect("P-256 player certificate")
            .pem();
        let player_p256_key = player_p256_pair.serialize_pem();

        Self {
            legacy_ca,
            legacy_key: legacy_key_pem,
            root,
            root_key,
            bridge,
            server_cert,
            server_key,
            player_mldsa_cert,
            player_mldsa_key,
            player_p256_cert,
            player_p256_key,
        }
    }

    fn name(common_name: &str) -> DistinguishedName {
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, common_name);
        dn
    }

    fn player_params(now: OffsetDateTime) -> CertificateParams {
        let mut params = CertificateParams::default();
        params.distinguished_name = Self::name(Self::PLAYER_CN);
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ClientAuth,
            ExtendedKeyUsagePurpose::ServerAuth,
        ];
        params.not_before = now - Duration::days(3);
        params.not_after = now + Duration::days(90);
        params.subject_alt_names = vec![
            SanType::DnsName("compat".try_into().expect("dns name")),
            SanType::DnsName("localhost".try_into().expect("dns name")),
            SanType::IpAddress(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)),
            SanType::IpAddress(std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)),
        ];
        params
    }

    /// A P-256 player certificate and key for `common_name`, signed by the legacy authority,
    /// with the parameters the previous release signs player certificates with.
    pub fn legacy_player(&self, common_name: &str) -> (String, String) {
        Self::legacy_player_from(&self.legacy_ca, &self.legacy_key, common_name)
    }

    /// The same, for an authority a real server wrote: its `ca.crt` and `ca.key`.
    pub fn legacy_player_from(
        legacy_ca: &str,
        legacy_key: &str,
        common_name: &str,
    ) -> (String, String) {
        let now = OffsetDateTime::now_utc();
        let legacy_issuer = Issuer::from_ca_cert_pem(
            legacy_ca,
            KeyPair::from_pem(legacy_key).expect("legacy key"),
        )
        .expect("legacy issuer");
        let pair = KeyPair::generate().expect("player key");
        let mut params = Self::player_params(now);
        params.distinguished_name = Self::name(common_name);
        let cert = params
            .signed_by(&pair, &legacy_issuer)
            .expect("P-256 player certificate")
            .pem();
        (cert, pair.serialize_pem())
    }

    /// Writes each PEM to `<field>.pem` under `dir`.
    pub fn write(&self, dir: &Path) {
        let files: [(&str, &String); 11] = [
            ("legacy_ca", &self.legacy_ca),
            ("legacy_key", &self.legacy_key),
            ("root", &self.root),
            ("root_key", &self.root_key),
            ("bridge", &self.bridge),
            ("server_cert", &self.server_cert),
            ("server_key", &self.server_key),
            ("player_mldsa_cert", &self.player_mldsa_cert),
            ("player_mldsa_key", &self.player_mldsa_key),
            ("player_p256_cert", &self.player_p256_cert),
            ("player_p256_key", &self.player_p256_key),
        ];
        for (name, pem) in files {
            std::fs::write(dir.join(format!("{name}.pem")), pem).expect("write fixture file");
        }
    }

    /// A certificate and key in one file, the form the previous release stores an identity in.
    pub fn identity_pem(cert: &str, key: &str) -> String {
        format!("{cert}\n{key}")
    }

    pub fn der(pem: &str) -> CertificateDer<'static> {
        rustls_pemfile::certs(&mut pem.as_bytes())
            .next()
            .expect("a certificate in the PEM")
            .expect("a readable certificate")
    }

    pub fn key_der(pem: &str) -> PrivateKeyDer<'static> {
        let key = rustls_pemfile::pkcs8_private_keys(&mut pem.as_bytes())
            .next()
            .expect("a key in the PEM")
            .expect("a readable key");
        PrivateKeyDer::Pkcs8(key)
    }

    pub fn player_mldsa_cert_der(&self) -> CertificateDer<'static> {
        Self::der(&self.player_mldsa_cert)
    }

    /// The roots a server trusts for client certificates while the bridge is active.
    pub fn client_roots(&self) -> Vec<CertificateDer<'static>> {
        vec![Self::der(&self.legacy_ca), Self::der(&self.root)]
    }

    /// The server certificate followed by the bridge.
    pub fn bridged_chain(&self) -> Vec<CertificateDer<'static>> {
        vec![Self::der(&self.server_cert), Self::der(&self.bridge)]
    }

    /// The server certificate alone.
    pub fn bare_chain(&self) -> Vec<CertificateDer<'static>> {
        vec![Self::der(&self.server_cert)]
    }
}
