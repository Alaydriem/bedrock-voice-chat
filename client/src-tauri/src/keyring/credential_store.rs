/// Per-server credential reads and writes, as the server state refresh needs them.
pub trait CredentialStore {
    fn get_credential(&mut self, server: &str, key: &str) -> Result<String, anyhow::Error>;

    fn set_credential(
        &mut self,
        server: &str,
        key: &str,
        value: &str,
    ) -> Result<(), anyhow::Error>;

    /// Replaces the certificate and its key together: both change, or neither does.
    fn set_certificate_pair(
        &mut self,
        server: &str,
        certificate: &str,
        certificate_key: &str,
    ) -> Result<(), anyhow::Error>;
}
