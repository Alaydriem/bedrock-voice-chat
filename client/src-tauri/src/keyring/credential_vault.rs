use std::io::Write;
use std::path::{Path, PathBuf};

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::{digest, rand};
use common::response::LoginResponse;

use super::VaultKey;

/// One AES-256-GCM-encrypted file per server, holding that server's whole `LoginResponse`.
///
/// The OS keyring stores only the 32-byte `VaultKey`, so a credential larger than a platform
/// keyring accepts (Windows Credential Manager caps a value at 2,560 characters) still fits.
/// The server URL is the associated data, so a file copied to another server's name is refused.
///
/// File layout: one version byte, a 12-byte random nonce, then the ciphertext and its 16-byte tag.
pub struct CredentialVault {
    dir: PathBuf,
}

impl CredentialVault {
    const VERSION: u8 = 1;
    const TAG_LENGTH: usize = 16;

    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The file that holds `server`'s vault.
    pub fn path_for(&self, server: &str) -> PathBuf {
        let digest = digest::digest(&digest::SHA256, server.as_bytes());
        let name: String = digest
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.dir.join(format!("{name}.vault"))
    }

    pub fn exists(&self, server: &str) -> bool {
        self.path_for(server).is_file()
    }

    /// Replaces `server`'s vault with `response`, or leaves the previous vault as it was.
    pub fn seal(
        &self,
        server: &str,
        key: &VaultKey,
        response: &LoginResponse,
    ) -> Result<(), anyhow::Error> {
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::fill(&mut nonce_bytes)
            .map_err(|_| anyhow::anyhow!("the system random source failed"))?;

        let mut sealed = serde_json::to_vec(response)?;
        Self::cipher(key)?
            .seal_in_place_append_tag(
                Nonce::from(&nonce_bytes),
                Aad::from(server.as_bytes()),
                &mut sealed,
            )
            .map_err(|_| anyhow::anyhow!("could not encrypt the credential vault"))?;

        let mut contents = Vec::with_capacity(1 + NONCE_LEN + sealed.len());
        contents.push(Self::VERSION);
        contents.extend_from_slice(&nonce_bytes);
        contents.extend_from_slice(&sealed);

        std::fs::create_dir_all(&self.dir)?;
        let path = self.path_for(server);
        let temporary = Self::temporary_for(&path);

        let written = Self::write_file(&temporary, &contents)
            .and_then(|()| std::fs::rename(&temporary, &path));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&temporary);
            return Err(e.into());
        }
        Ok(())
    }

    /// `None` when `server` has no vault. An error when the file is not a vault this key opens
    /// for this server.
    pub fn open(
        &self,
        server: &str,
        key: &VaultKey,
    ) -> Result<Option<LoginResponse>, anyhow::Error> {
        let contents = match std::fs::read(self.path_for(server)) {
            Ok(contents) => contents,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };

        if contents.len() < 1 + NONCE_LEN + Self::TAG_LENGTH {
            anyhow::bail!("the credential vault is truncated");
        }
        if contents[0] != Self::VERSION {
            anyhow::bail!("the credential vault has an unknown version {}", contents[0]);
        }

        let mut nonce_bytes = [0u8; NONCE_LEN];
        nonce_bytes.copy_from_slice(&contents[1..1 + NONCE_LEN]);
        let mut sealed = contents[1 + NONCE_LEN..].to_vec();

        let opened = Self::cipher(key)?
            .open_in_place(
                Nonce::from(&nonce_bytes),
                Aad::from(server.as_bytes()),
                &mut sealed,
            )
            .map_err(|_| anyhow::anyhow!("the credential vault does not open with this key"))?;

        Ok(Some(serde_json::from_slice(opened)?))
    }

    pub fn remove(&self, server: &str) -> Result<(), anyhow::Error> {
        let path = self.path_for(server);
        let _ = std::fs::remove_file(Self::temporary_for(&path));
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    fn cipher(key: &VaultKey) -> Result<LessSafeKey, anyhow::Error> {
        let unbound = UnboundKey::new(&AES_256_GCM, key.as_bytes())
            .map_err(|_| anyhow::anyhow!("the vault key is not usable"))?;
        Ok(LessSafeKey::new(unbound))
    }

    fn temporary_for(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(".tmp");
        PathBuf::from(name)
    }

    fn write_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
        let mut file = std::fs::File::create(path)?;
        file.write_all(contents)?;
        file.flush()?;
        file.sync_all()
    }
}
