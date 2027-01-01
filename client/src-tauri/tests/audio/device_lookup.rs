use bvc_client_lib::audio::{AudioDeviceEnumerator, DeviceLookup};
use common::structs::audio::{AudioDevice, AudioDeviceHost, AudioDeviceType};

const GONE: &str = "wasapi:{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}";

fn output(id: &str, name: &str, host: AudioDeviceHost) -> AudioDevice {
    AudioDevice {
        io: AudioDeviceType::OutputDevice,
        id: id.to_string(),
        name: name.to_string(),
        host,
        stream_configs: vec![],
        display_name: "Test".to_string(),
    }
}

#[test]
fn either_field_can_say_default() {
    assert!(DeviceLookup::is_default(&output(GONE, "default", AudioDeviceHost::Wasapi)));
    assert!(DeviceLookup::is_default(&output("default", "Speakers", AudioDeviceHost::Wasapi)));
    assert!(!DeviceLookup::is_default(&output(GONE, "Speakers", AudioDeviceHost::Wasapi)));
}

// The stored ID is the old default, which can be gone while the new default works. Its format is
// what the new device was opened with.
#[test]
fn a_default_device_ignores_its_stored_id() {
    let device = output(GONE, "default", AudioDeviceHost::Wasapi);
    if DeviceLookup::present_id(&device).is_none() {
        eprintln!("skipped: this computer has no default output device");
        return;
    }

    let configs = AudioDeviceEnumerator::refresh_device_config(&device);

    assert!(configs.is_some_and(|configs| !configs.is_empty()));
}

#[test]
fn a_named_device_that_is_gone_has_no_format() {
    let device = output(GONE, "Speakers", AudioDeviceHost::Wasapi);

    assert!(AudioDeviceEnumerator::refresh_device_config(&device).is_none());
}

#[test]
fn a_named_device_that_is_gone_is_not_present() {
    let device = output(GONE, "Speakers", AudioDeviceHost::Wasapi);

    assert_eq!(DeviceLookup::present_id(&device), None);
}

// A query would load the driver, and it repeats for as long as the device is waited for.
#[test]
fn an_asio_device_is_never_looked_up() {
    let device = output("default", "default", AudioDeviceHost::Asio);

    assert_eq!(DeviceLookup::present_id(&device), None);
}
