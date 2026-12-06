#[derive(Debug, thiserror::Error)]
pub enum RegistryTlsError {
    #[error("the registry certificate chain holds no certificate")]
    EmptyChain,
}
