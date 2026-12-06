use aws_lc_rs::rand;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

use super::KeyringError;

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

    pub fn generate() -> Result<Self, KeyringError> {
        let mut bytes = [0u8; Self::LENGTH];
        rand::fill(&mut bytes).map_err(|_| KeyringError::RandomSource)?;
        Ok(Self { bytes })
    }

    pub fn from_base64(encoded: &str) -> Result<Self, KeyringError> {
        let decoded = BASE64
            .decode(encoded.trim())
            .map_err(|_| KeyringError::KeyNotBase64)?;
        let bytes: [u8; Self::LENGTH] =
            decoded
                .try_into()
                .map_err(|decoded: Vec<u8>| KeyringError::KeyLength {
                    actual: decoded.len(),
                    expected: Self::LENGTH,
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
