/// A signed play certificate chain, and whether the node held one before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayIssued {
    // PEM, leaf first.
    pub chain_pem: String,
    // True when the node already had a successful play issuance, under any name.
    pub renewal: bool,
}
