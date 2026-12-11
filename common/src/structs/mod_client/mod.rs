//! The JSON a Java mod and `bvc_server_lib` exchange for the mod's own requests to a BVC
//! server.

mod chat_drain;
mod chat_socket_state;
mod config;
mod error_report;
mod request;
mod response;

pub use chat_drain::ModChatDrain;
pub use chat_socket_state::ModChatSocketState;
pub use config::ModClientConfig;
pub use error_report::ModClientErrorReport;
pub use request::ModHttpRequest;
pub use response::ModHttpResponse;
