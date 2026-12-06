/// A reason a Rocket listener cannot start or stop running.
///
/// Rocket's own error is not `Sync`, so the launch and ignite variants carry its text.
#[derive(Debug, thiserror::Error)]
pub enum RocketManagerError {
    #[error("the public listener has no client certificate verifier")]
    NoClientVerifier,
    #[error("Rocket launch error: {0}")]
    Launch(String),
    #[error("Rocket ignite error: {0}")]
    Ignite(String),
    #[error("Rocket config error: {0}")]
    Config(anyhow::Error),
}
