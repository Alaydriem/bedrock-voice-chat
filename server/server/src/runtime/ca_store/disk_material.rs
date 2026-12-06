use anyhow::{Context, Result};
use common::curia;
use std::fs;
use std::path::{Path, PathBuf};

use super::RootCa;

/// The certificate files the TLS stacks read from `certs_path`.
pub struct CaDiskMaterial;

impl CaDiskMaterial {
    const ROOT_CERTIFICATE: &'static str = "ca.crt";
    const ROOT_KEY: &'static str = "ca.key";
    const SERVER_CERTIFICATE: &'static str = "server.crt";
    const SERVER_KEY: &'static str = "server.key";

    /// Writes the root as `ca.crt` and `ca.key`.
    ///
    /// A file that already matches is left alone. A displaced file equal to the legacy
    /// certificate or the legacy key is overwritten: both stay in the database, so no copy is
    /// kept and no P-256 key remains on disk. A displaced `ca.key` that is a P-256 key is
    /// overwritten as well. Any other differing file is renamed to `.superseded-<unix>` first.
    pub fn write_root(
        dir: &Path,
        root: &RootCa,
        legacy: Option<&str>,
        legacy_key: Option<&str>,
    ) -> Result<()> {
        fs::create_dir_all(dir).with_context(|| format!("creating certs dir {}", dir.display()))?;
        let now = chrono::Utc::now().timestamp();

        for (name, contents, known) in [
            (Self::ROOT_CERTIFICATE, root.certificate_pem(), legacy),
            (Self::ROOT_KEY, root.key_pem(), legacy_key),
        ] {
            let path = dir.join(name);
            match fs::read_to_string(&path) {
                Ok(existing) if existing == contents => continue,
                Ok(existing) if known.is_some_and(|value| value == existing) => {}
                Ok(existing) if name == Self::ROOT_KEY && Self::is_legacy_key(&existing) => {
                    curia::info!(
                        "Replacing a P-256 authority key on disk. No copy is kept.",
                        { "path": path.display().to_string() }
                    );
                }
                Ok(_) => {
                    let superseded = dir.join(format!("{name}.superseded-{now}"));
                    fs::rename(&path, &superseded).with_context(|| {
                        format!("preserving {} as {}", path.display(), superseded.display())
                    })?;
                    curia::warn!(
                        "The stored certificate authority differs from the file on disk. The database is authoritative; the displaced file is preserved.",
                        { "path": path.display().to_string(), "preserved_as": superseded.display().to_string() }
                    );
                }
                Err(_) => {}
            }
            Self::write_atomically(&path, contents)?;
        }
        Ok(())
    }

    /// Writes the server chain and key as `server.crt` and `server.key`.
    pub fn write_server(dir: &Path, chain_pem: &str, key_pem: &str) -> Result<()> {
        fs::create_dir_all(dir).with_context(|| format!("creating certs dir {}", dir.display()))?;
        Self::write_atomically(&dir.join(Self::SERVER_CERTIFICATE), chain_pem)?;
        Self::write_atomically(&dir.join(Self::SERVER_KEY), key_pem)?;
        Ok(())
    }

    /// The server chain and key, when both files exist.
    pub fn read_server(dir: &Path) -> Option<(String, String)> {
        let chain = fs::read_to_string(dir.join(Self::SERVER_CERTIFICATE)).ok()?;
        let key = fs::read_to_string(dir.join(Self::SERVER_KEY)).ok()?;
        Some((chain, key))
    }

    /// The paths the HTTPS listener presents. A certificate that names `<certs_path>/ca.crt`
    /// is the legacy authority's own certificate, so it maps to the server chain files.
    /// Returns `true` when the paths were replaced.
    pub fn presented_paths(
        certificate: &str,
        key: &str,
        certs_path: &str,
    ) -> (String, String, bool) {
        let dir = Path::new(certs_path);
        let ca = dir.join(Self::ROOT_CERTIFICATE);
        let names_ca = match (fs::canonicalize(certificate), fs::canonicalize(&ca)) {
            (Ok(left), Ok(right)) => left == right,
            _ => Path::new(certificate) == ca,
        };
        if names_ca {
            (
                dir.join(Self::SERVER_CERTIFICATE)
                    .to_string_lossy()
                    .into_owned(),
                dir.join(Self::SERVER_KEY).to_string_lossy().into_owned(),
                true,
            )
        } else {
            (certificate.to_string(), key.to_string(), false)
        }
    }

    fn is_legacy_key(pem: &str) -> bool {
        rcgen::KeyPair::from_pem(pem)
            .is_ok_and(|key| key.algorithm() == &rcgen::PKCS_ECDSA_P256_SHA256)
    }

    fn write_atomically(path: &Path, content: &str) -> Result<()> {
        let tmp: PathBuf = {
            let mut p = path.as_os_str().to_owned();
            p.push(".tmp");
            PathBuf::from(p)
        };
        fs::write(&tmp, content).with_context(|| format!("writing tmp file {}", tmp.display()))?;
        fs::rename(&tmp, path)
            .with_context(|| format!("renaming {} -> {}", tmp.display(), path.display()))?;
        Ok(())
    }
}
