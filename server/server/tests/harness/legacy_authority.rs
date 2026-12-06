use std::path::Path;

use bvc_server_lib::runtime::ca_cert::CaCertManager;
use rcgen::KeyPair;
use time::OffsetDateTime;

/// A P-256 authority as a deployment before the ML-DSA-87 root holds it.
pub struct LegacyAuthority;

impl LegacyAuthority {
    /// A fresh key and a certificate issued by it for `sans`, as `(certificate_pem, key_pem)`.
    pub fn generate(sans: &[String]) -> (String, String) {
        Self::generate_at(sans, OffsetDateTime::now_utc())
    }

    /// The same, with a validity window that starts at `now`.
    pub fn generate_at(sans: &[String], now: OffsetDateTime) -> (String, String) {
        let key_pem = KeyPair::generate().expect("legacy key").serialize_pem();
        let certificate_pem = CaCertManager::resign_legacy("", &key_pem, sans, now)
            .expect("legacy certificate")
            .expect("an empty certificate is signed");
        (certificate_pem, key_pem)
    }

    /// Writes `ca.crt` and `ca.key` into `dir`.
    pub fn write(dir: &Path, sans: &[String]) -> (String, String) {
        Self::write_at(dir, sans, OffsetDateTime::now_utc())
    }

    pub fn write_at(dir: &Path, sans: &[String], now: OffsetDateTime) -> (String, String) {
        std::fs::create_dir_all(dir).expect("certs dir");
        let (certificate, key) = Self::generate_at(sans, now);
        std::fs::write(dir.join("ca.crt"), &certificate).expect("ca.crt");
        std::fs::write(dir.join("ca.key"), &key).expect("ca.key");
        (certificate, key)
    }
}
