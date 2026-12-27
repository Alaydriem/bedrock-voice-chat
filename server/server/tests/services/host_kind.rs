use bvc_server_lib::services::HostKind;

#[test]
fn known_values_parse_regardless_of_case_and_padding() {
    assert_eq!(HostKind::parse("docker"), HostKind::Docker);
    assert_eq!(HostKind::parse(" Docker "), HostKind::Docker);
    assert_eq!(HostKind::parse("powernukkitx"), HostKind::PowerNukkitX);
}

#[test]
fn empty_is_standalone_and_garbage_is_unknown() {
    assert_eq!(HostKind::parse(""), HostKind::Standalone);
    assert_eq!(HostKind::parse("kubernetes; drop table"), HostKind::Unknown);
}

#[test]
fn only_a_server_outside_a_mod_checks_for_updates() {
    for kind in [HostKind::Standalone, HostKind::Docker] {
        assert!(kind.checks_for_updates(), "{}", kind.as_str());
    }
    for kind in [
        HostKind::Paper,
        HostKind::Fabric,
        HostKind::PowerNukkitX,
        HostKind::Unknown,
    ] {
        assert!(!kind.checks_for_updates(), "{}", kind.as_str());
    }
}
