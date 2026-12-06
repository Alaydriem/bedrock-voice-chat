//! Certificate service for player authentication

mod error;

pub use error::CertificateServiceError;

use std::fs;
use std::sync::Arc;

use common::crypto::MlDsaSigningKey;
use rcgen::{
    Certificate, CertificateParams, DistinguishedName, ExtendedKeyUsagePurpose, Issuer, KeyPair,
    SanType,
};
use time::{Duration, OffsetDateTime};

/// Service for certificate operations for player authentication.
/// Caches the root CA issuer (cert + keypair) to avoid repeated file I/O.
pub struct CertificateService {
    issuer: Issuer<'static, MlDsaSigningKey>,
    root_der: Vec<u8>,
}

impl CertificateService {
    pub fn new(certs_path: &str) -> Result<Self, anyhow::Error> {
        let root_pem = fs::read_to_string(format!("{}/ca.crt", certs_path))?;
        let root_der = x509_parser::pem::parse_x509_pem(root_pem.as_bytes())
            .map_err(CertificateServiceError::ReadRootCertificate)?
            .1
            .contents;
        Ok(Self {
            issuer: Self::load_root_ca(certs_path)?,
            root_der,
        })
    }

    /// Whether a player must be given a new certificate: the stored one is close to its
    /// end, carries a legacy name, or is not an ML-DSA-87 certificate from the root; or the
    /// certificate the player presented on this request is not one.
    pub fn needs_refresh(
        &self,
        player: &entity::player::Model,
        presented_der: Option<&[u8]>,
    ) -> bool {
        player.is_certificate_expiring().unwrap_or(false)
            || player.has_legacy_certificate_cn(&player.game)
            || !self.is_current_pem(&player.certificate)
            || presented_der.is_some_and(|der| !self.is_current_der(der))
    }

    /// Whether the PEM holds an ML-DSA-87 certificate signed by the root.
    pub fn is_current_pem(&self, pem: &str) -> bool {
        match x509_parser::pem::parse_x509_pem(pem.as_bytes()) {
            Ok((_, parsed)) => self.is_current_der(&parsed.contents),
            Err(_) => false,
        }
    }

    /// Whether the certificate uses ML-DSA-87 and its signature verifies under the root's
    /// public key.
    pub fn is_current_der(&self, der: &[u8]) -> bool {
        use common::crypto::X509SignatureVerifier;

        let Ok((_, certificate)) = x509_parser::parse_x509_certificate(der) else {
            return false;
        };
        if certificate.signature_algorithm.algorithm.to_id_string()
            != X509SignatureVerifier::ML_DSA_87_OID
        {
            return false;
        }
        let Ok((_, root)) = x509_parser::parse_x509_certificate(&self.root_der) else {
            return false;
        };
        X509SignatureVerifier::verify_certificate(&certificate, root.public_key()).is_ok()
    }

    pub fn new_shared(certs_path: &str) -> Result<Arc<Self>, anyhow::Error> {
        Ok(Arc::new(Self::new(certs_path)?))
    }

    pub fn sign_player_cert(
        &self,
        player_name: &str,
        game: &common::Game,
    ) -> Result<(Certificate, KeyPair), anyhow::Error> {
        self.build_signed_cert(&format!("{}:{}", game.as_str(), player_name), player_name)
    }

    /// Single cert-issuance path shared by all leaf-cert callers. The CN is set
    /// to `cn_identity` and a DNS SAN is added for `san_host`; all other cert
    /// parameters (EKU, validity window, loopback SANs) are fixed here.
    fn build_signed_cert(
        &self,
        cn_identity: &str,
        san_host: &str,
    ) -> Result<(Certificate, KeyPair), anyhow::Error> {
        let mut dn = DistinguishedName::new();
        dn.push(rcgen::DnType::CommonName, cn_identity.to_string());

        let mut params = CertificateParams::default();

        params.distinguished_name = dn;
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ClientAuth,
            ExtendedKeyUsagePurpose::ServerAuth,
        ];
        params.not_before = OffsetDateTime::now_utc()
            .checked_sub(Duration::days(3))
            .unwrap();
        params.not_after = OffsetDateTime::now_utc() + Duration::days(90);

        let mut subject_alt_names = Vec::new();
        // A DNS name is IA5 (ASCII) only. Modern gamertags may use other scripts; the
        // identity is carried by the Common Name, so those certificates simply omit it.
        if san_host.is_ascii() {
            subject_alt_names.push(SanType::DnsName(san_host.to_string().try_into()?));
        }
        subject_alt_names.extend([
            SanType::DnsName(String::from("localhost").try_into()?),
            SanType::IpAddress(std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1))),
            SanType::IpAddress(std::net::IpAddr::V6(std::net::Ipv6Addr::new(
                0, 0, 0, 0, 0, 0, 0, 1,
            ))),
        ]);
        params.subject_alt_names = subject_alt_names;

        let key_pair = KeyPair::generate_for(&rcgen::PKCS_ML_DSA_87)?;
        match params.signed_by(&key_pair, &self.issuer) {
            Ok(cert) => Ok((cert, key_pair)),
            Err(_) => Err(CertificateServiceError::GenerateCertificate.into()),
        }
    }

    fn load_root_ca(
        certificate_path: &str,
    ) -> Result<Issuer<'static, MlDsaSigningKey>, anyhow::Error> {
        let root_ca_path_str = format!("{}/{}", certificate_path, "ca.crt");
        let root_ca_key_path_str = format!("{}/{}", certificate_path, "ca.key");
        let root_key = MlDsaSigningKey::from_pkcs8_pem(&fs::read_to_string(root_ca_key_path_str)?)?;
        let issuer = Issuer::from_ca_cert_pem(&fs::read_to_string(root_ca_path_str)?, root_key)?;
        Ok(issuer)
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::runtime::ca_cert::RootCertificate;

    fn make_service() -> (CertificateService, TempDir) {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().to_str().expect("utf-8 path");
        let (certificate, key) =
            RootCertificate::generate(OffsetDateTime::now_utc()).expect("root generation");
        fs::write(dir.path().join("ca.crt"), certificate).expect("write ca.crt");
        fs::write(dir.path().join("ca.key"), key).expect("write ca.key");
        let service = CertificateService::new(path).expect("CertificateService::new");
        (service, dir)
    }

    fn extract_cn(cert: &Certificate) -> String {
        let pem = cert.pem();
        let (_, x509) = x509_parser::pem::parse_x509_pem(pem.as_bytes()).unwrap();
        let x509 = x509.parse_x509().unwrap();
        x509.subject()
            .iter_common_name()
            .next()
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    }

}
