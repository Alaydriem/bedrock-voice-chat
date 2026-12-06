/// Why a sign-in did not complete.
///
/// The rendered text is what the screens route on (`FaultCatalog`), so each message is exact.
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    /// The server check failed before a login was posted.
    #[error("{detail}")]
    ServerCheckFailed { detail: String },

    #[error("{code}: server protocol {server_protocol}, app protocol {app_protocol}")]
    ProtocolMismatch {
        code: &'static str,
        server_protocol: String,
        app_protocol: String,
    },

    /// The server refused the login with 426; `code` is `VER01` or `VER02`.
    #[error("{code}: {message}")]
    UpgradeRequired { code: &'static str, message: String },

    #[error("Login response contained no data")]
    NoData,

    #[error("Login response could not be parsed")]
    Unparseable {
        #[source]
        source: tauri_plugin_http::reqwest::Error,
    },

    #[error("403 Forbidden: the server denied access for this account")]
    Forbidden,

    #[error("401 Unauthorized: the sign-in did not complete; please sign in again")]
    Unauthorized,

    #[error("502 Bad Gateway: Xbox Live could not be reached; please try again")]
    BadGateway,

    #[error("Login failed: server returned HTTP {status}")]
    UnexpectedStatus {
        status: tauri_plugin_http::reqwest::StatusCode,
    },

    /// The request never completed; `message` is the described transport failure.
    #[error("{message}")]
    Transport { message: String },
}
