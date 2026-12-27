//! `bvc_update_check`: answers without a handle, and reports a failure as null.

use std::ffi::CStr;
use std::sync::Mutex;

use bvc_server_lib::ffi::{bvc_free_string, bvc_get_last_error, bvc_update_check};
use serde_json::json;

use crate::services::acme::stub::StubServer;

// The base URL is a process-wide variable, and `cargo test` shares one process.
static ENVIRONMENT: Mutex<()> = Mutex::new(());

struct UpdateSite {
    runtime: tokio::runtime::Runtime,
    stub: StubServer,
}

impl UpdateSite {
    fn open() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a runtime for the stub");
        let stub = runtime.block_on(StubServer::launch());
        unsafe { std::env::set_var("BVC_UPDATE_BASE_URL", &stub.base_url) };
        Self { runtime, stub }
    }

    fn close(self) {
        unsafe { std::env::remove_var("BVC_UPDATE_BASE_URL") };
        self.runtime.shutdown_background();
    }
}

#[test]
fn update_check_returns_the_status_json() {
    let _guard = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    let site = UpdateSite::open();
    site.stub
        .state
        .responses
        .lock()
        .unwrap()
        .push(("/".to_string(), json!({ "display_version": "9.9.9" })));

    let raw = bvc_update_check();
    assert!(!raw.is_null());
    let text = unsafe { CStr::from_ptr(raw) }.to_string_lossy().into_owned();
    unsafe { bvc_free_string(raw) };
    site.close();

    let status: serde_json::Value = serde_json::from_str(&text).expect("status is JSON");
    assert_eq!(status["latest"], "9.9.9");
    assert_eq!(status["current"], bvc_server_lib::VERSION);
}

#[test]
fn update_check_returns_null_on_failure() {
    let _guard = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    let site = UpdateSite::open();
    site.stub
        .state
        .statuses
        .lock()
        .unwrap()
        .push(("/".to_string(), 500));

    let raw = bvc_update_check();
    site.close();

    assert!(raw.is_null());
    assert!(!bvc_get_last_error().is_null());
}
