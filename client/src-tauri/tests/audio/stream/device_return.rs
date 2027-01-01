use bvc_client_lib::audio::{DeviceReturn, NativeDeviceId};
use common::structs::audio::AudioDeviceType;

const INPUT: AudioDeviceType = AudioDeviceType::InputDevice;
const OUTPUT: AudioDeviceType = AudioDeviceType::OutputDevice;

fn id(name: &str) -> Option<NativeDeviceId> {
    Some(NativeDeviceId::new(name))
}

#[test]
fn a_device_that_returns_is_reported_once() {
    let mut returns = DeviceReturn::new();
    returns.wait(&INPUT, None);

    assert!(returns.observe(&INPUT, id("usb")));
    assert!(!returns.observe(&INPUT, id("usb")));
}

// The device was still listed at the last failed try, and went away and came back after it.
#[test]
fn a_device_that_leaves_and_returns_is_reported() {
    let mut returns = DeviceReturn::new();
    returns.wait(&INPUT, id("usb"));

    assert!(!returns.observe(&INPUT, None));
    assert!(returns.observe(&INPUT, id("usb")));
}

#[test]
fn a_new_default_device_is_reported() {
    let mut returns = DeviceReturn::new();
    returns.wait(&OUTPUT, id("speakers"));

    assert!(returns.observe(&OUTPUT, id("headset")));
}

// Another application holds it, or it is broken for good. A retry here has no reason to succeed
// and would report the same error again for as long as BVC runs.
#[test]
fn a_device_that_never_left_is_not_reported() {
    let mut returns = DeviceReturn::new();
    returns.wait(&INPUT, id("usb"));

    for _ in 0..100 {
        assert!(!returns.observe(&INPUT, id("usb")));
    }
}

#[test]
fn a_device_that_is_still_gone_is_not_reported() {
    let mut returns = DeviceReturn::new();
    returns.wait(&INPUT, id("usb"));

    assert!(!returns.observe(&INPUT, None));
    assert!(!returns.observe(&INPUT, None));
}

// The user left the session. A microphone plugged in afterwards must stay closed.
#[test]
fn a_cancelled_wait_reports_nothing() {
    let mut returns = DeviceReturn::new();
    returns.wait(&INPUT, None);

    returns.cancel(&INPUT);

    assert!(!returns.is_waiting(&INPUT));
    assert!(!returns.observe(&INPUT, id("usb")));
}

#[test]
fn the_two_devices_wait_separately() {
    let mut returns = DeviceReturn::new();
    returns.wait(&INPUT, None);

    assert!(!returns.is_waiting(&OUTPUT));
    assert!(!returns.observe(&OUTPUT, id("speakers")));

    returns.wait(&OUTPUT, None);
    returns.cancel(&OUTPUT);

    assert!(returns.observe(&INPUT, id("usb")));
}

// Each report starts five rebuilds that log errors. The failed tries in between cancel the wait
// and start it again, which must not give the device a fresh count.
#[test]
fn a_device_that_comes_and_goes_but_never_opens_is_reported_a_few_times() {
    let mut returns = DeviceReturn::new();
    let mut reported = 0;

    for _ in 0..20 {
        returns.cancel(&INPUT);
        returns.wait(&INPUT, None);
        if returns.observe(&INPUT, id("headset")) {
            reported += 1;
        }
    }

    assert_eq!(reported, DeviceReturn::MAX_REPORTS);
}

#[test]
fn a_device_that_opened_gets_the_full_count_again() {
    let mut returns = DeviceReturn::new();
    for _ in 0..DeviceReturn::MAX_REPORTS {
        returns.wait(&INPUT, None);
        assert!(returns.observe(&INPUT, id("usb")));
    }

    returns.opened(&INPUT);
    assert!(!returns.is_waiting(&INPUT));

    returns.wait(&INPUT, None);
    assert!(returns.observe(&INPUT, id("usb")));
}
