/// A step of the play boot that asks the registry for something and can give up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayStage {
    Preflight,
    Claim,
    Issuance,
}

impl PlayStage {
    /// The word an operator reads in a status line.
    pub fn label(self) -> &'static str {
        match self {
            Self::Preflight => "Preflight",
            Self::Claim => "Claim",
            Self::Issuance => "Certificate",
        }
    }
}
