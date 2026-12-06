/// A DNS-01 issuance step the CA did not allow.
#[derive(Debug, thiserror::Error)]
pub enum AcmeChallengeError {
    #[error("no DNS-01 challenge offered")]
    NoDns01Offered,
}
