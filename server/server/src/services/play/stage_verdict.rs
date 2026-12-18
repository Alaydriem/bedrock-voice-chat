/// What one answer from the registry means for a stage's attempt count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayStageVerdict {
    /// A concrete refusal. Counts toward the stage's limit.
    Counts,
    /// The registry asked this server to wait. Never counts.
    Waits,
    /// Retrying cannot help. The stage ends at once, with this cause.
    Stops(&'static str),
    /// No concrete answer: the registry could not be reached or did not reply. Never counts.
    Uncounted,
}
