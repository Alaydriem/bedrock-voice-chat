/// A value read back from the store, and whether every part of it was read.
pub struct StoredRecord<T> {
    pub record: T,
    /// False when a prior keyring entry could not be read. The value is then partial and must
    /// not be written anywhere as if it were whole.
    pub complete: bool,
}
