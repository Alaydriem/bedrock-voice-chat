use bvc_client_lib::audio::{AudioCommandError, AudioDeviceError, DeviceFault};

/// The system error is the innermost cause of a failed open. Losing it would send a player whose
/// audio is held by a call to a screen that says no device is connected.
#[test]
fn a_held_device_is_still_recognisable_in_the_webview() {
    let refused = || {
        anyhow::anyhow!("An error unknown to the coreaudio-rs API occurred, OSStatus: 561017449")
            .context("Error opening the stream with the OS")
    };

    for (error, code) in [
        (
            AudioCommandError::NoInputDevice(refused()),
            "NO_INPUT_DEVICE",
        ),
        (
            AudioCommandError::NoOutputDevice(refused()),
            "NO_OUTPUT_DEVICE",
        ),
    ] {
        let sent = serde_json::to_value(&error).unwrap();
        let text = sent.as_str().unwrap();

        assert!(text.starts_with(code), "{text}");
        assert!(DeviceFault::is_held_elsewhere(text), "{text}");
    }
}

#[test]
fn an_incompatible_device_keeps_the_code_the_dashboard_routes_on() {
    let error = AudioCommandError::from(AudioDeviceError::Incompatible {
        display_name: "Default Device".to_string(),
    });

    assert!(error.to_string().starts_with("INCOMPATIBLE_DEVICE"));
}
