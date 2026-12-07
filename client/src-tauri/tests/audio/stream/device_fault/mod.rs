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
fn config_rejection_includes_the_wasapi_invalid_argument() {
    assert!(DeviceFault::is_config_rejection(ErrorKind::BackendError));
    assert!(DeviceFault::is_config_rejection(ErrorKind::UnsupportedConfig));
    assert!(DeviceFault::is_config_rejection(ErrorKind::InvalidInput));

    assert!(!DeviceFault::is_config_rejection(ErrorKind::DeviceNotAvailable));
    assert!(!DeviceFault::is_config_rejection(ErrorKind::Xrun));
}
