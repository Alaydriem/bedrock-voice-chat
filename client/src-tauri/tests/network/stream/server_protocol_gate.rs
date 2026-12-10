use bvc_client_lib::network::ServerProtocolGate;
use common::consts::version::PROTOCOL_VERSION;

// A config read that failed says nothing about the server, so the connect goes ahead and
// the datagram decode check stays the fallback.
#[test]
fn an_unknown_server_version_is_admitted() {
    assert_eq!(ServerProtocolGate::admit(None), Ok(None));
}

#[test]
fn an_older_server_major_is_refused() {
    let check = ServerProtocolGate::admit(Some("3.5.0")).expect_err("an older major is refused");

    assert_eq!(check.server_version, "3.5.0");
    assert!(!check.client_too_old);
}

#[test]
fn the_current_version_is_admitted() {
    let check = ServerProtocolGate::admit(Some(PROTOCOL_VERSION))
        .expect("the current version is admitted")
        .expect("a known version is returned");

    assert!(check.compatible);
}
