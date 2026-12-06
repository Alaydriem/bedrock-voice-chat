use bvc_relay_service::play::PlayRootPin;
use common::rustls::PlayRoots;

#[test]
fn the_pinned_roots_are_the_common_builtin_roots() {
    assert_eq!(
        PlayRootPin::roots().expect("the pinned roots parse"),
        PlayRoots::builtin().expect("the built-in roots parse")
    );
}
