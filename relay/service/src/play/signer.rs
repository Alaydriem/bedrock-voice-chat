use super::error::PlayError;
use super::intermediate_signer::IntermediateSigner;
use super::local_signer::LocalSigner;

// Who signs play certificates. An enum, not a trait object: the set is closed.
pub enum PlaySigner {
    Intermediate(IntermediateSigner),
    Local(LocalSigner),
}

impl PlaySigner {
    // The chain as PEM, leaf first.
    pub fn sign(&self, csr_der: &[u8], fqdn: &str) -> Result<String, PlayError> {
        match self {
            Self::Intermediate(signer) => signer.sign(csr_der, fqdn),
            Self::Local(signer) => signer.sign(csr_der, fqdn),
        }
    }

    // True when it logged a warning about the signing certificate.
    pub fn check_expiry(&self, now: i64) -> bool {
        match self {
            Self::Intermediate(signer) => signer.check_expiry(now),
            Self::Local(_) => false,
        }
    }
}
