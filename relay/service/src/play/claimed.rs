/// A node's play name, and whether this claim created it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayClaimed {
    pub label: String,
    // False when the node already held the name.
    pub new: bool,
}
