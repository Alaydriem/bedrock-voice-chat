use std::ffi::{CStr, CString, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use common::errors::ModClientError;
use common::structs::mod_client::{ModClientConfig, ModClientErrorReport, ModHttpRequest};
use serde::Serialize;

use super::{ModChatSocket, ModClient, ModClientOptions};
use crate::ffi::error::FfiError;

/// The logic behind the `bvc_client_*` and `bvc_chat_socket_*` exports.
///
/// Every failure is recorded for `bvc_get_last_error` as a [`ModClientErrorReport`] in JSON,
/// so the Java side branches on `kind` rather than reading text. A panic is caught and
/// reported the same way, because one unwinding across `extern "C"` aborts the JVM.
pub struct ClientFfi;

impl ClientFfi {
    pub fn guard<T>(name: &str, sentinel: T, body: impl FnOnce() -> T) -> T {
        match catch_unwind(AssertUnwindSafe(body)) {
            Ok(value) => value,
            Err(_) => {
                Self::record(&ModClientError::Protocol(format!("panic in {name}")).report("", None));
                sentinel
            }
        }
    }

    pub fn create(config_json: *const c_char) -> *mut ModClient {
        let result = Self::read::<ModClientConfig>(config_json).and_then(|config| {
            ModClient::new(config, ModClientOptions::production()?)
        });
        match result {
            Ok(client) => Box::into_raw(Box::new(client)),
            Err(error) => {
                Self::record(&error.report("", None));
                ptr::null_mut()
            }
        }
    }

    pub fn request(client: *mut ModClient, request_json: *const c_char) -> *mut c_char {
        let Some(client) = Self::client(client) else {
            return ptr::null_mut();
        };
        let result = Self::read::<ModHttpRequest>(request_json)
            .and_then(|request| client.request(request));
        match result {
            Ok(response) => Self::json(&response),
            Err(error) => {
                Self::record_for(client, &error);
                ptr::null_mut()
            }
        }
    }

    pub fn destroy(client: *mut ModClient) {
        if !client.is_null() {
            drop(unsafe { Box::from_raw(client) });
        }
    }

    pub fn socket_open(client: *mut ModClient) -> *mut ModChatSocket {
        let Some(client) = Self::client(client) else {
            return ptr::null_mut();
        };
        match ModChatSocket::open(client) {
            Ok(socket) => Box::into_raw(Box::new(socket)),
            Err(error) => {
                Self::record_for(client, &error);
                ptr::null_mut()
            }
        }
    }

    pub fn socket_send(socket: *mut ModChatSocket, text: *const c_char) -> c_int {
        let Some(socket) = Self::socket(socket) else {
            return -1;
        };
        let result = Self::read_text(text).and_then(|text| socket.send(text));
        match result {
            Ok(()) => 0,
            Err(error) => {
                Self::record(&error.report(socket.host(), Some(socket.port())));
                -1
            }
        }
    }

    pub fn socket_drain(socket: *mut ModChatSocket) -> *mut c_char {
        match Self::socket(socket) {
            Some(socket) => Self::json(&socket.drain()),
            None => ptr::null_mut(),
        }
    }

    pub fn socket_close(socket: *mut ModChatSocket) {
        if !socket.is_null() {
            drop(unsafe { Box::from_raw(socket) });
        }
    }

    fn client<'a>(client: *mut ModClient) -> Option<&'a ModClient> {
        if client.is_null() {
            Self::record(&ModClientError::Protocol("client handle is null".to_string()).report("", None));
            return None;
        }
        Some(unsafe { &*client })
    }

    fn socket<'a>(socket: *mut ModChatSocket) -> Option<&'a ModChatSocket> {
        if socket.is_null() {
            Self::record(&ModClientError::Protocol("socket handle is null".to_string()).report("", None));
            return None;
        }
        Some(unsafe { &*socket })
    }

    fn read_text(text: *const c_char) -> Result<String, ModClientError> {
        if text.is_null() {
            return Err(ModClientError::Protocol("a string argument is null".to_string()));
        }
        unsafe { CStr::from_ptr(text) }
            .to_str()
            .map(str::to_string)
            .map_err(|e| ModClientError::Protocol(e.to_string()))
    }

    fn read<T: serde::de::DeserializeOwned>(json: *const c_char) -> Result<T, ModClientError> {
        let text = Self::read_text(json)?;
        serde_json::from_str(&text).map_err(|e| ModClientError::Protocol(e.to_string()))
    }

    fn json<T: Serialize>(value: &T) -> *mut c_char {
        match serde_json::to_string(value).ok().and_then(|text| CString::new(text).ok()) {
            Some(text) => text.into_raw(),
            None => {
                Self::record(
                    &ModClientError::Protocol("a reply could not be encoded".to_string()).report("", None),
                );
                ptr::null_mut()
            }
        }
    }

    fn record_for(client: &ModClient, error: &ModClientError) {
        let port = client.endpoint().ok().map(|endpoint| endpoint.port());
        Self::record(&error.report(client.host(), port));
    }

    fn record(report: &ModClientErrorReport) {
        let text = serde_json::to_string(report).unwrap_or_else(|_| report.message.clone());
        FfiError::set_last_error(&text);
    }
}
