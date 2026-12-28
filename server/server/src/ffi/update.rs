use std::ffi::{CString, c_char};
use std::ptr;

use common::errors::UpdateCheckError;
use common::structs::update::UpdateStatus;

use super::error::FfiError;
use crate::services::UpdateService;

struct UpdateFfi;

impl UpdateFfi {
    fn check() -> Result<UpdateStatus, UpdateCheckError> {
        let service = UpdateService::for_this_build()?;
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| UpdateCheckError::Request(e.to_string()))?
            .block_on(service.check())
    }
}

/// Ask whether a newer BVC release than this library has been published.
///
/// Needs no server or client handle, so a mod can call it in embedded and external mode.
/// BLOCKS on the network: never call it from the game server thread.
///
/// # Returns
/// * `UpdateStatus` JSON, to free with `bvc_free_string`. `latest` is null when this library is
///   the newest release
/// * Null when the check failed (see `bvc_get_last_error`)
#[unsafe(no_mangle)]
pub extern "C" fn bvc_update_check() -> *mut c_char {
    ffi_guard!("bvc_update_check", ptr::null_mut(), {
        let status = match UpdateFfi::check() {
            Ok(status) => status,
            Err(e) => {
                FfiError::set_last_error(&e.to_string());
                return ptr::null_mut();
            }
        };

        let json = match serde_json::to_string(&status) {
            Ok(json) => json,
            Err(e) => {
                FfiError::set_last_error(&format!("Failed to encode the update status: {}", e));
                return ptr::null_mut();
            }
        };
        match CString::new(json) {
            Ok(text) => text.into_raw(),
            Err(e) => {
                FfiError::set_last_error(&format!("Failed to build C string: {}", e));
                ptr::null_mut()
            }
        }
    })
}
