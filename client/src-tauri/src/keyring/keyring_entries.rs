use super::KeyringError;

/// The per-server entries a platform keyring holds, one string value per key.
///
/// `get` separates an entry that does not exist (`Ok(None)`) from a keyring that failed to answer
/// (`Err`). The two are different decisions for the caller: a missing entry may be created, an
/// entry that could not be read may still be there.
pub trait KeyringEntries {
    fn get(&self, server: &str, key: &str) -> Result<Option<String>, KeyringError>;

    fn set(&self, server: &str, key: &str, value: &str) -> Result<(), KeyringError>;

    fn delete(&self, server: &str, key: &str) -> Result<(), KeyringError>;
}
