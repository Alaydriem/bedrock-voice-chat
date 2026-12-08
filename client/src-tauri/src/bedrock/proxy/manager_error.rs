/// Why the Bedrock proxy manager could not start.
#[derive(Debug, thiserror::Error)]
pub enum BedrockProxyManagerError {
    #[error("Bedrock manager is already running")]
    AlreadyRunning,

    #[error("Backend missing — manager already started once")]
    BackendMissing,
}
