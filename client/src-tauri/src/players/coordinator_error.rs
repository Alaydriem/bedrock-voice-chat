/// Why a player-settings change could not be resolved to a server.
#[derive(Debug, thiserror::Error)]
pub enum CoordinatorError {
    #[error("no server is currently selected")]
    NoServerSelected,

    #[error("application state is not available")]
    AppStateUnavailable,
}
