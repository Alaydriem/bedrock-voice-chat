/// What one pass of the hourly certificate authority tick changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaTickOutcome {
    Unchanged,
    ServerCertificateRenewed,
    BridgeRetired,
}
