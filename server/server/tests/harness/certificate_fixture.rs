use std::sync::Arc;

use anyhow::Result;
use bvc_server_lib::runtime::ca_cert::RootCertificate;
use bvc_server_lib::services::CertificateService;
use tempfile::TempDir;

/// An ML-DSA-87 root in a temp directory plus a `CertificateService` that signs from it.
///
/// `CertificateService::new` loads the root CA off disk and fails if it is absent, so a test
/// that needs to mint a realistic leaf has to stand one up first. The root is made the way
/// `CaRotationService` makes it.
pub struct CertificateFixture {
    pub service: Arc<CertificateService>,
    _dir: TempDir,
}

impl CertificateFixture {
    pub fn create() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let certs_path = dir.path().join("certs");
        std::fs::create_dir_all(&certs_path)?;

        let (certificate, key) = RootCertificate::generate(time::OffsetDateTime::now_utc())?;
        std::fs::write(certs_path.join("ca.crt"), certificate)?;
        std::fs::write(certs_path.join("ca.key"), key)?;

        let service = CertificateService::new_shared(certs_path.to_str().unwrap())?;
        Ok(Self {
            service,
            _dir: dir,
        })
    }

    // The directory holding `ca.crt`, which a login response embeds.
    pub fn certs_path(&self) -> String {
        self._dir.path().join("certs").to_string_lossy().into_owned()
    }
}
