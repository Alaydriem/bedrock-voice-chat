//! Generates an ML-DSA-87 root, as the production `CaRotationService` does.

use anyhow::Result;
use bvc_server_lib::runtime::ca_cert::RootCertificate;
use rocket::time::OffsetDateTime;

pub struct GeneratedCa {
    pub cert_pem: String,
    pub key_pem: String,
}

impl GeneratedCa {
    pub fn generate(_san: &[String]) -> Result<Self> {
        let (cert_pem, key_pem) = RootCertificate::generate(OffsetDateTime::now_utc())?;
        Ok(Self { cert_pem, key_pem })
    }
}
