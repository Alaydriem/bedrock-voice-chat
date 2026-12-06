/// The two authorities a deployment can hold, by the row each occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaGeneration {
    Legacy,
    Root,
}

impl CaGeneration {
    pub fn row_id(self) -> i32 {
        match self {
            Self::Legacy => 1,
            Self::Root => 2,
        }
    }

    pub fn algorithm(self) -> &'static str {
        match self {
            Self::Legacy => "ecdsa-p256",
            Self::Root => "ml-dsa-87",
        }
    }
}
