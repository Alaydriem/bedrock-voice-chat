#[derive(Debug, thiserror::Error)]
pub enum AcmeStorageError {
    #[error("storing an ACME certificate before its account: the account row must exist first")]
    AccountMissing,
}
