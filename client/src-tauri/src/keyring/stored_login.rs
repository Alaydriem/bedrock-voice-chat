use common::response::LoginResponse;

/// A login read back from the store, and whether every part of it was read.
pub struct StoredLogin {
    pub response: LoginResponse,
    /// False when a beta.27 entry could not be read. The login is then partial and must not be
    /// written anywhere as if it were whole.
    pub complete: bool,
}
