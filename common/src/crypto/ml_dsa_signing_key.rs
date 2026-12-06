use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::pki_types::pem::PemObject;

use crate::errors::CryptoError;

pub struct MlDsaSigningKey {
    pair: PqdsaKeyPair,
}

impl std::fmt::Debug for MlDsaSigningKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MlDsaSigningKey")
            .field("algorithm", &"ML-DSA-87")
            .finish_non_exhaustive()
    }
}

impl MlDsaSigningKey {
    pub fn generate() -> Result<Self, CryptoError> {
        let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING)
            .map_err(|_| CryptoError::KeyRejected("key generation failed".to_string()))?;
        Ok(Self { pair })
    }

    pub fn from_pkcs8_der(der: &[u8]) -> Result<Self, CryptoError> {
        let pair = PqdsaKeyPair::from_pkcs8(&ML_DSA_87_SIGNING, der)
            .map_err(|e| CryptoError::KeyRejected(e.to_string()))?;
        Ok(Self { pair })
    }

    pub fn from_pkcs8_pem(pem: &str) -> Result<Self, CryptoError> {
        let der = PrivatePkcs8KeyDer::from_pem_slice(pem.as_bytes())
            .map_err(|e| CryptoError::Pem(e.to_string()))?;
        Self::from_pkcs8_der(der.secret_pkcs8_der())
    }

    pub fn serialize_pkcs8_pem(&self) -> Result<String, CryptoError> {
        let document = self
            .pair
            .to_pkcs8v1()
            .map_err(|_| CryptoError::KeyRejected("key export failed".to_string()))?;
        let encoded = STANDARD.encode(document.as_ref());
        let mut pem = String::from("-----BEGIN PRIVATE KEY-----\n");
        for line in encoded.as_bytes().chunks(64) {
            // base64 output is ASCII
            pem.push_str(&String::from_utf8_lossy(line));
            pem.push('\n');
        }
        pem.push_str("-----END PRIVATE KEY-----\n");
        Ok(pem)
    }

    pub fn public_key_raw(&self) -> &[u8] {
        self.pair.public_key().as_ref()
    }
}

#[cfg(feature = "pki")]
impl rcgen::PublicKeyData for MlDsaSigningKey {
    fn der_bytes(&self) -> &[u8] {
        self.public_key_raw()
    }

    fn algorithm(&self) -> &'static rcgen::SignatureAlgorithm {
        &rcgen::PKCS_ML_DSA_87
    }
}

#[cfg(feature = "pki")]
impl rcgen::SigningKey for MlDsaSigningKey {
    fn sign(&self, msg: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        let mut signature = vec![0u8; ML_DSA_87_SIGNING.signature_len()];
        let written = self
            .pair
            .sign(msg, &mut signature)
            .map_err(|_| rcgen::Error::RemoteKeyError)?;
        signature.truncate(written);
        Ok(signature)
    }
}
