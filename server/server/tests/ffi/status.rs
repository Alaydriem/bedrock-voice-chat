//! `bvc_server_status`: readable before start, after a failed start, and never through a
//! null handle.

use std::ffi::{CStr, CString};
use std::ptr;

use bvc_server_lib::ffi::{
    RuntimeHandle, bvc_free_string, bvc_server_create, bvc_server_destroy, bvc_server_start,
    bvc_server_status,
};
use tempfile::TempDir;

// A server that keeps its database, logs and certificates in `dir`.
fn config(dir: &TempDir, tls: serde_json::Value) -> CString {
    let root = dir.path();
    let json = serde_json::json!({
        "database": { "database": root.join("bvc.sqlite3").to_string_lossy() },
        "log": { "path": root.join("logs").to_string_lossy() },
        "server": {
            "port": 8444,
            "quic_port": 8443,
            "advertised_quic_ports": [8443],
            "tls": tls,
        },
    });
    CString::new(json.to_string()).expect("no nul in the config")
}

fn status(handle: *mut RuntimeHandle) -> serde_json::Value {
    let raw = unsafe { bvc_server_status(handle) };
    assert!(!raw.is_null(), "status is readable");
    let text = unsafe { CStr::from_ptr(raw) }.to_string_lossy().into_owned();
    unsafe { bvc_free_string(raw) };
    serde_json::from_str(&text).expect("status is JSON")
}

fn certs(dir: &TempDir) -> String {
    dir.path().join("certs").to_string_lossy().into_owned()
}

#[test]
fn status_before_start_is_starting() {
    let dir = tempfile::tempdir().unwrap();
    let config = config(&dir, serde_json::json!({ "certs_path": certs(&dir) }));
    let handle = unsafe { bvc_server_create(config.as_ptr()) };
    assert!(!handle.is_null());

    let status = status(handle);

    assert_eq!(status["phase"], "starting");
    assert_eq!(status["tls_source"], "manual");
    assert_eq!(status["tcp_port"], 8444);
    assert_eq!(status["quic_port"], 8443);
    assert!(status["help_url"].is_null());
    unsafe { bvc_server_destroy(handle) };
}

#[test]
fn status_after_a_failed_start_is_failed() {
    let dir = tempfile::tempdir().unwrap();
    let config = config(
        &dir,
        serde_json::json!({ "certs_path": certs(&dir), "play": { "address": "not-an-ip" } }),
    );
    let handle = unsafe { bvc_server_create(config.as_ptr()) };
    assert!(!handle.is_null());

    let result = unsafe { bvc_server_start(handle) };

    assert_ne!(result, 0, "a bad play address stops the start");
    let status = status(handle);
    assert_eq!(status["phase"], "failed");
    assert_eq!(status["tls_source"], "play");
    assert!(
        status["reason"].as_str().is_some_and(|reason| reason.contains("not-an-ip")),
        "{status}"
    );
    assert_eq!(
        status["help_url"],
        "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/"
    );
    unsafe { bvc_server_destroy(handle) };
}

// A private address is refused before the registry is asked, and the help link names it.
#[test]
fn a_private_play_address_fails_with_its_help_link() {
    let dir = tempfile::tempdir().unwrap();
    let config = config(
        &dir,
        serde_json::json!({ "certs_path": certs(&dir), "play": { "address": "10.0.0.1" } }),
    );
    let handle = unsafe { bvc_server_create(config.as_ptr()) };
    assert!(!handle.is_null());

    let result = unsafe { bvc_server_start(handle) };

    assert_ne!(result, 0);
    let status = status(handle);
    assert_eq!(status["phase"], "failed");
    assert_eq!(
        status["help_url"],
        "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/#the-address-is-private"
    );
    assert!(
        status["reason"].as_str().is_some_and(|reason| reason.contains("server.tls.play.address")),
        "{status}"
    );
    unsafe { bvc_server_destroy(handle) };
}

#[test]
fn status_with_a_null_handle_is_null() {
    assert!(unsafe { bvc_server_status(ptr::null_mut()) }.is_null());
}
