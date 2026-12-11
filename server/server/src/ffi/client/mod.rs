//! A Java mod's own connection to a BVC server in external mode: HTTP requests and the chat
//! WebSocket, over the same TLS policy as the BVC apps.

mod client_ffi;
mod exports;
mod mod_chat_socket;
mod mod_client;
mod mod_client_options;

pub use client_ffi::ClientFfi;
pub use exports::{
    bvc_chat_socket_close, bvc_chat_socket_drain, bvc_chat_socket_open, bvc_chat_socket_send,
    bvc_client_create, bvc_client_destroy, bvc_client_request,
};
pub use mod_chat_socket::ModChatSocket;
pub use mod_client::ModClient;
pub use mod_client_options::ModClientOptions;
