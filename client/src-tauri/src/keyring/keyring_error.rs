/// Why a credential could not be read from or written to the keyring or the vault.
///
/// `Get`, `Set` and `Delete` carry the keyring plugin's error and render its text after the key.
/// `NotFound` is the one read answer that means the entry does not exist; every other read
/// failure is a different variant, because a caller may create a missing entry and must never
/// replace one that could not be read.
#[derive(Debug, thiserror::Error)]
pub enum KeyringError {
    #[error("the system random source failed")]
    RandomSource,

    #[error("could not encrypt the credential vault")]
    VaultEncrypt,

    #[error("the credential vault does not open with this key")]
    VaultOpen,

    #[error("the credential vault is truncated")]
    VaultTruncated,

    #[error("the credential vault has an unknown version {version}")]
    VaultVersion { version: u8 },

    #[error("the vault key is not usable")]
    KeyNotUsable,

    #[error("the vault key is not valid base64")]
    KeyNotBase64,

    #[error("the vault key is {actual} bytes, expected {expected}")]
    KeyLength { actual: usize, expected: usize },

    #[error("The credential vault key is missing from the keyring")]
    VaultKeyMissing,

    #[error("Failed to get keyring password for {key}: not found")]
    NotFound { key: String },

    #[error("Unexpected credential type for {key}")]
    UnexpectedCredentialType { key: String },

    #[error("Failed to set keyring password for {key}: {error}")]
    Set {
        key: String,
        error: tauri_plugin_keyring::Error,
    },

    #[error("Failed to get keyring password for {key}: {error}")]
    Get {
        key: String,
        error: tauri_plugin_keyring::Error,
    },

    #[error("Failed to delete keyring password for {key}: {error}")]
    Delete {
        key: String,
        error: tauri_plugin_keyring::Error,
    },

    #[error("Failed to initialize keyring service: {error}")]
    Initialize { error: tauri_plugin_keyring::Error },

    #[error("Failed to resolve the store directory: {error}")]
    StoreDir { error: tauri_plugin_store::Error },

    #[error("The store path has no parent directory")]
    StoreDirMissing,

    #[error("The stored credentials could not be read in full, so none was changed")]
    PartialRead,

    #[error("No stored value for {key}")]
    NoStoredValue { key: String },

    #[error("{key} is not a stored credential")]
    NotStoredCredential { key: String },

    #[error("{label}: {message}")]
    Labelled { label: String, message: String },

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Certificate(anyhow::Error),
}
