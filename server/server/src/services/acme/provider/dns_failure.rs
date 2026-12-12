/// What went wrong at the DNS provider, in terms every DNS-01 provider shares.
///
/// Each provider maps its own replies onto these, so the advice an operator reads depends
/// on the class and the provider, never on how one provider happens to phrase an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsFailure {
    // The provider refused the credentials.
    Credentials,
    // The credentials work, but they cannot manage this domain.
    Domain,
    // The provider refused to create the challenge record.
    Record,
    // The provider could not be reached: network, timeout, or a server error.
    Unreachable,
    // The record was created, but public DNS did not show it in time.
    Propagation,
}

impl DnsFailure {
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::Unreachable | Self::Propagation)
    }
}
