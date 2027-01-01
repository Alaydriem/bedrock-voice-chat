mod reporter;

use bvc_client_lib::audio::DeviceFault;
use rodio::cpal::ErrorKind;

#[test]
fn an_xrun_keeps_the_stream() {
    let fault = DeviceFault::classify(ErrorKind::Xrun);

    assert_eq!(fault, DeviceFault::Xrun);
    assert!(!fault.requires_rebuild());
}

#[test]
fn a_reroute_keeps_the_stream() {
    let fault = DeviceFault::classify(ErrorKind::DeviceChanged);

    assert_eq!(fault, DeviceFault::Rerouted);
    assert!(!fault.requires_rebuild());
}

#[test]
fn a_realtime_refusal_keeps_the_stream() {
    let fault = DeviceFault::classify(ErrorKind::RealtimeDenied);

    assert_eq!(fault, DeviceFault::RealtimeDenied);
    assert!(!fault.requires_rebuild());
}

#[test]
fn a_lost_or_invalid_device_is_rebuilt() {
    for kind in [
        ErrorKind::DeviceNotAvailable,
        ErrorKind::StreamInvalidated,
        ErrorKind::BackendError,
        ErrorKind::Other,
        ErrorKind::DeviceBusy,
        ErrorKind::PermissionDenied,
    ] {
        let fault = DeviceFault::classify(kind);

        assert_eq!(fault, DeviceFault::Rebuild, "{kind:?}");
        assert!(fault.requires_rebuild(), "{kind:?}");
    }
}

#[test]
fn an_ios_priority_refusal_is_audio_held_elsewhere() {
    let refused = "Failed to build input stream: Error { kind: BackendError, message: \
        Some(\"An error unknown to the coreaudio-rs API occurred, OSStatus: 561017449\") }";

    assert!(DeviceFault::is_held_elsewhere(refused));
}

#[test]
fn an_unrelated_failure_is_not_audio_held_elsewhere() {
    assert!(!DeviceFault::is_held_elsewhere("Audio route changed"));
    assert!(!DeviceFault::is_held_elsewhere(
        "Failed to build input stream: DeviceNotAvailable"
    ));
}

#[test]
fn config_rejection_includes_the_wasapi_invalid_argument() {
    assert!(DeviceFault::is_config_rejection(ErrorKind::BackendError));
    assert!(DeviceFault::is_config_rejection(ErrorKind::UnsupportedConfig));
    assert!(DeviceFault::is_config_rejection(ErrorKind::InvalidInput));

    assert!(!DeviceFault::is_config_rejection(ErrorKind::DeviceNotAvailable));
    assert!(!DeviceFault::is_config_rejection(ErrorKind::Xrun));
}

#[test]
fn a_thread_mode_conflict_is_recognised_by_its_number() {
    assert!(DeviceFault::is_thread_mode_conflict(
        "Failed to get audio client: Cannot change thread mode after it is set. \
            (os error -2147417850)"
    ));
    assert!(DeviceFault::is_thread_mode_conflict(
        "Failed to get audio client: Der Threadmodus kann nicht mehr geändert werden. \
            (os error -2147417850)"
    ));

    assert!(!DeviceFault::is_thread_mode_conflict(
        "Failed to initialize audio client (os error -2004287478)"
    ));
}
