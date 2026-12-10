use common::response::api::config::ProtocolCompatibility;
use common::structs::packet::{ServerErrorPacket, ServerErrorType};

#[test]
fn a_compatible_client_gets_no_refusal() {
    assert!(
        ServerErrorPacket::for_protocol(&ProtocolCompatibility::between("4.0.0", "4.1.0"))
            .is_none()
    );
}

#[test]
fn a_newer_major_client_is_refused_with_a_server_update_message() {
    let refusal =
        ServerErrorPacket::for_protocol(&ProtocolCompatibility::between("3.5.0", "4.0.0"))
            .expect("a newer major is refused");

    match refusal.error_type {
        ServerErrorType::VersionIncompatible {
            client_version,
            server_version,
        } => {
            assert_eq!(client_version, "4.0.0");
            assert_eq!(server_version, "3.5.0");
        }
        other => panic!("expected VersionIncompatible, got {other:?}"),
    }
    assert!(refusal.message.contains("must be updated"), "{}", refusal.message);
}

#[test]
fn an_older_client_is_refused_with_a_client_update_message() {
    let refusal =
        ServerErrorPacket::for_protocol(&ProtocolCompatibility::between("4.1.0", "4.0.0"))
            .expect("an older minor is refused");

    assert!(refusal.message.contains("too old"), "{}", refusal.message);
}
