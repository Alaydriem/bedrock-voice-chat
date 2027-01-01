/// One device that failed to open, and the native device that was there when it did.
#[derive(Debug, Default)]
pub(super) struct Waiting {
    /// `None` when there was no device at all.
    pub(super) seen: Option<String>,
}
