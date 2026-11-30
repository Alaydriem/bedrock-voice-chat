/// What a pseudonymized field holds, and so how its reference is computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PseudonymKind {
    Player,
    Server,
}
