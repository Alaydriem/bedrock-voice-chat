use x509_parser::prelude::FromDer;
use x509_parser::x509::SubjectPublicKeyInfo;

use super::X509SignatureVerifier;
use crate::errors::CryptoError;

#[derive(Debug, Clone)]
pub struct SpkiPublicKey {
    algorithm: &'static rcgen::SignatureAlgorithm,
    key: Vec<u8>,
}

impl SpkiPublicKey {
    pub fn from_der(spki_der: &[u8]) -> Result<Self, CryptoError> {
        let (rest, spki) = SubjectPublicKeyInfo::from_der(spki_der)
            .map_err(|e| CryptoError::Malformed(e.to_string()))?;
        if !rest.is_empty() {
            return Err(CryptoError::Malformed(
                "trailing bytes in SubjectPublicKeyInfo".to_string(),
            ));
        }

        if spki.algorithm.algorithm.to_id_string() == X509SignatureVerifier::ML_DSA_87_OID {
            return Ok(Self {
                algorithm: &rcgen::PKCS_ML_DSA_87,
                key: spki.subject_public_key.data.to_vec(),
            });
        }

        let other = rcgen::SubjectPublicKeyInfo::from_der(spki_der)
            .map_err(|_| CryptoError::UnsupportedAlgorithm)?;
        Ok(Self {
            algorithm: rcgen::PublicKeyData::algorithm(&other),
            key: rcgen::PublicKeyData::der_bytes(&other).to_vec(),
        })
    }
}

impl rcgen::PublicKeyData for SpkiPublicKey {
    fn der_bytes(&self) -> &[u8] {
        &self.key
    }

    fn algorithm(&self) -> &'static rcgen::SignatureAlgorithm {
        self.algorithm
    }
}
