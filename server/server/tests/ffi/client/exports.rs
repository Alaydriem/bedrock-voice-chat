use std::ffi::{CStr, CString};
use std::ptr;

use bvc_server_lib::ffi::bvc_get_last_error;
use bvc_server_lib::ffi::client::{
    bvc_chat_socket_drain, bvc_chat_socket_send, bvc_client_create, bvc_client_destroy,
    bvc_client_request,
};
use common::structs::mod_client::ModClientErrorReport;

use super::play_chain::TestCa;
use super::tls_listener::{TlsListener, TlsVersions};

struct LastError;

impl LastError {
    fn report() -> ModClientErrorReport {
        let text = unsafe { CStr::from_ptr(bvc_get_last_error()) }
            .to_str()
            .expect("UTF-8 error text");
        serde_json::from_str(text).expect("the last error is a report")
    }
}

#[test]
fn create_rejects_json_it_cannot_read() {
    let client = unsafe { bvc_client_create(c"{not json".as_ptr()) };

    assert!(client.is_null());
    assert_eq!(LastError::report().kind, "protocol");
}

// The production client trusts public roots and the built-in play roots only, so a chain
// from a test root is refused, and the refusal crosses the boundary as its kind.
#[test]
fn a_request_failure_crosses_as_its_kind() {
    let unrelated = TestCa::unrelated_root();
    let listener = TlsListener::start(unrelated.leaf(&["127.0.0.1"]), TlsVersions::Tls13, 200, "");
    let config = CString::new(format!(
        "{{\"server\":\"https://127.0.0.1:{}\",\"access_token\":\"t\"}}",
        listener.port()
    ))
    .expect("a C string");
    let client = unsafe { bvc_client_create(config.as_ptr()) };
    assert!(!client.is_null());

    let request = c"{\"method\":\"GET\",\"path\":\"/api/config\"}";
    let response = unsafe { bvc_client_request(client, request.as_ptr()) };
    let report = LastError::report();
    unsafe { bvc_client_destroy(client) };

    assert!(response.is_null());
    assert_eq!(report.kind, "certificate_untrusted");
    assert_eq!(report.host, "127.0.0.1");
    assert_eq!(report.port, Some(listener.port()));
}

#[test]
fn null_handles_fail_without_crashing() {
    let request = c"{\"method\":\"GET\",\"path\":\"/\"}";

    assert!(unsafe { bvc_client_request(ptr::null_mut(), request.as_ptr()) }.is_null());
    assert_eq!(unsafe { bvc_chat_socket_send(ptr::null_mut(), c"x".as_ptr()) }, -1);
    assert!(unsafe { bvc_chat_socket_drain(ptr::null_mut()) }.is_null());
    unsafe { bvc_client_destroy(ptr::null_mut()) };
    assert_eq!(LastError::report().kind, "protocol");
}
