use aws_lc_rs::rand;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

/// The 32-byte AES-256-GCM key that opens one server's credential vault.
///
/// It is the only secret the OS keyring holds for a server. Its `Debug` output carries no key
/// bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct VaultKey {
    bytes: [u8; Self::LENGTH],
}

impl VaultKey {
    pub const LENGTH: usize = 32;

    pub fn generate() -> Result<Self, anyhow::Error> {
        let mut bytes = [0u8; Self::LENGTH];
        rand::fill(&mut bytes).map_err(|_| anyhow::anyhow!("the system random source failed"))?;
        Ok(Self { bytes })
    }

    pub fn from_base64(encoded: &str) -> Result<Self, anyhow::Error> {
        let decoded = BASE64
            .decode(encoded.trim())
            .map_err(|_| anyhow::anyhow!("the vault key is not valid base64"))?;
        let bytes: [u8; Self::LENGTH] = decoded.try_into().map_err(|decoded: Vec<u8>| {
            anyhow::anyhow!(
                "the vault key is {} bytes, expected {}",
                decoded.len(),
                Self::LENGTH
            )
        })?;
        Ok(Self { bytes })
    }

    pub fn to_base64(&self) -> String {
        BASE64.encode(self.bytes)
    }

    pub(super) fn as_bytes(&self) -> &[u8; Self::LENGTH] {
        &self.bytes
    }
}

impl std::fmt::Debug for VaultKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VaultKey(..)")
    }
}
