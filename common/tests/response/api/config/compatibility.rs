use common::response::api::config::{ProtocolCompatibility, ProtocolFault};
use common::structs::packet::PacketType;

#[test]
fn the_same_major_and_minor_are_compatible() {
    let check = ProtocolCompatibility::between("2.1.0", "2.1.0");

    assert!(check.compatible);
    assert!(!check.client_too_old);
}

// Patch releases do not change the wire format, so they must not split a fleet.
#[test]
fn a_differing_patch_is_still_compatible() {
    assert!(ProtocolCompatibility::between("2.1.7", "2.1.0").compatible);
}

#[test]
fn a_behind_client_is_incompatible_and_says_which_side_is_behind() {
    let check = ProtocolCompatibility::between("2.2.0", "2.1.0");

    assert!(!check.compatible);
    assert!(check.client_too_old);
}

// A minor adds protocol without changing what exists, so a newer client still speaks
// everything an older server does.
#[test]
fn a_client_with_a_newer_minor_is_compatible() {
    let check = ProtocolCompatibility::between("2.1.0", "2.2.0");

    assert!(check.compatible);
    assert!(!check.client_too_old);
}

#[test]
fn a_differing_major_is_incompatible() {
    assert!(!ProtocolCompatibility::between("3.0.0", "2.1.0").compatible);
}

// A major is a new protocol, so an older server cannot be spoken to even by a newer client.
#[test]
fn a_newer_client_major_is_incompatible() {
    let check = ProtocolCompatibility::between("3.5.0", "4.0.0");

    assert!(!check.compatible);
    assert!(!check.client_too_old);
}

#[test]
fn an_older_client_major_is_too_old() {
    let check = ProtocolCompatibility::between("4.0.0", "3.9.0");

    assert!(!check.compatible);
    assert!(check.client_too_old);
}

#[test]
fn server_has_minor_compares_the_server_minor() {
    let check = ProtocolCompatibility::between("4.2.0", "4.3.0");

    assert!(check.server_has_minor(2));
    assert!(!check.server_has_minor(3));
}

#[test]
fn an_incompatible_server_has_no_minor() {
    assert!(!ProtocolCompatibility::between("3.0.0", "4.0.0").server_has_minor(0));
}

#[test]
fn a_compatible_server_reads_every_current_packet_type() {
    let check = ProtocolCompatibility::between("4.0.0", "4.0.0");

    assert!(check.server_reads(&PacketType::AudioFrame));
    assert!(check.server_reads(&PacketType::PlayerPreference));
}

#[test]
fn an_incompatible_server_reads_nothing() {
    assert!(!ProtocolCompatibility::between("3.5.0", "4.0.0").server_reads(&PacketType::AudioFrame));
}

// An unparseable version reads as 0.0 rather than panicking: a server that answers
// with nonsense is a server we cannot talk to, which is the same conclusion.
#[test]
fn an_unparseable_version_is_treated_as_zero() {
    let check = ProtocolCompatibility::between("banana", "2.1.0");

    assert!(!check.compatible);
    assert!(!check.client_too_old);
}

#[test]
fn a_patch_difference_has_no_fault() {
    assert_eq!(ProtocolCompatibility::between("3.5.0", "3.5.7").fault(), None);
}

#[test]
fn a_newer_server_asks_for_a_client_update() {
    assert_eq!(
        ProtocolCompatibility::between("3.5.0", "3.4.0").fault(),
        Some(ProtocolFault::ClientTooOld)
    );
}

#[test]
fn an_older_server_major_asks_for_a_server_update() {
    assert_eq!(
        ProtocolCompatibility::between("3.5.0", "4.0.0").fault(),
        Some(ProtocolFault::ServerTooOld)
    );
}

#[test]
fn a_client_with_a_newer_minor_has_no_fault() {
    assert_eq!(ProtocolCompatibility::between("3.4.0", "3.5.0").fault(), None);
}

#[test]
fn both_versions_are_reported_back_for_the_message() {
    let check = ProtocolCompatibility::between("2.2.0", "2.1.0");

    assert_eq!(check.server_version, "2.2.0");
    assert_eq!(check.client_version, "2.1.0");
}
