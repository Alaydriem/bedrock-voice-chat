//! The C surface a Java mod calls in external mode. Each export only delegates to
//! [`ClientFfi`]. On failure an export returns null or -1 and `bvc_get_last_error` holds a
//! `ModClientErrorReport` as JSON. Returned strings are freed with `bvc_free_string`.

use std::ffi::{c_char, c_int};
use std::ptr;

use super::{ClientFfi, ModChatSocket, ModClient};

/// Creates a client from a `ModClientConfig` JSON document.
///
/// # Safety
/// `config_json` must be null or a valid null-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bvc_client_create(config_json: *const c_char) -> *mut ModClient {
    ClientFfi::guard("bvc_client_create", ptr::null_mut(), || {
        ClientFfi::create(config_json)
    })
}

/// Sends a `ModHttpRequest` JSON document and returns the `ModHttpResponse` JSON. Blocks.
///
/// # Safety
/// `client` must be null or a live handle from `bvc_client_create`; `request_json` must be
/// null or a valid null-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bvc_client_request(
    client: *mut ModClient,
    request_json: *const c_char,
) -> *mut c_char {
    ClientFfi::guard("bvc_client_request", ptr::null_mut(), || {
        ClientFfi::request(client, request_json)
    })
}

/// Frees a client. Close every chat socket opened on it first.
///
/// # Safety
/// `client` must be null or a handle from `bvc_client_create` not yet destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bvc_client_destroy(client: *mut ModClient) {
    ClientFfi::guard("bvc_client_destroy", (), || ClientFfi::destroy(client))
}

/// Opens the chat WebSocket. Blocks until it is open or has failed.
///
/// # Safety
/// `client` must be null or a live handle from `bvc_client_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bvc_chat_socket_open(client: *mut ModClient) -> *mut ModChatSocket {
    ClientFfi::guard("bvc_chat_socket_open", ptr::null_mut(), || {
        ClientFfi::socket_open(client)
    })
}

/// Queues one text frame. Returns 0, or -1 when the socket is closed.
///
/// # Safety
/// `socket` must be null or a live handle from `bvc_chat_socket_open`; `text` must be null
/// or a valid null-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bvc_chat_socket_send(socket: *mut ModChatSocket, text: *const c_char) -> c_int {
    ClientFfi::guard("bvc_chat_socket_send", -1, || ClientFfi::socket_send(socket, text))
}

/// The `ModChatDrain` JSON: frames since the last drain and the socket's state.
///
/// # Safety
/// `socket` must be null or a live handle from `bvc_chat_socket_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bvc_chat_socket_drain(socket: *mut ModChatSocket) -> *mut c_char {
    ClientFfi::guard("bvc_chat_socket_drain", ptr::null_mut(), || {
        ClientFfi::socket_drain(socket)
    })
}

/// Closes and frees a chat socket.
///
/// # Safety
/// `socket` must be null or a handle from `bvc_chat_socket_open` not yet closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bvc_chat_socket_close(socket: *mut ModChatSocket) {
    ClientFfi::guard("bvc_chat_socket_close", (), || ClientFfi::socket_close(socket))
}
