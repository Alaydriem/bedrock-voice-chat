/// Why the WebSocket server could not start, or refused a command.
#[derive(Debug, thiserror::Error)]
pub enum WebSocketError {
    #[error("internal listener bound but reported no endpoint")]
    NoInternalEndpoint,

    #[error("WebSocket server already running")]
    AlreadyRunning,

    #[error("WebSocket config not set")]
    ConfigNotSet,

    #[error("the WebSocket server has no access token yet")]
    NoAccessToken,

    #[error("No config available")]
    NoConfig,

    /// The voice mode forbids the command; the text is the guard's own explanation.
    #[error("{0}")]
    Refused(String),

    #[error("No target with id {id}")]
    UnknownTarget { id: String },
}
