use super::VaultKey;

/// What the keyring holds for a server's vault key.
pub(super) enum KeySlot {
    Missing,
    Unusable,
    Present(VaultKey),
}
