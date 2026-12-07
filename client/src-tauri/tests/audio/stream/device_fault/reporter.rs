use bvc_client_lib::audio::DeviceFaultReporter;
use bvc_client_lib::audio::stream::StreamRecoveryEvent;
use common::structs::audio::AudioDeviceType;
use rodio::cpal::{Error, ErrorKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::mpsc::{UnboundedReceiver, error::TryRecvError, unbounded_channel};

fn reporter(
    device_type: AudioDeviceType,
) -> (
    DeviceFaultReporter,
    Arc<AtomicBool>,
    UnboundedReceiver<StreamRecoveryEvent>,
) {
    let shutdown = Arc::new(AtomicBool::new(false));
    let (tx, rx) = unbounded_channel();
    (
        DeviceFaultReporter::new(device_type, shutdown.clone(), tx),
        shutdown,
        rx,
    )
}

fn drain(rx: &mut UnboundedReceiver<StreamRecoveryEvent>) -> Vec<StreamRecoveryEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

#[test]
fn an_xrun_neither_stops_nor_rebuilds() {
    let (reporter, shutdown, mut rx) = reporter(AudioDeviceType::InputDevice);

    reporter.report(Error::new(ErrorKind::Xrun));

    assert!(!shutdown.load(Ordering::SeqCst));
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn a_reroute_neither_stops_nor_rebuilds() {
    let (reporter, shutdown, mut rx) = reporter(AudioDeviceType::InputDevice);

    reporter.report(Error::new(ErrorKind::DeviceChanged));

    assert!(!shutdown.load(Ordering::SeqCst));
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn a_lost_device_stops_and_requests_one_rebuild() {
    let (reporter, shutdown, mut rx) = reporter(AudioDeviceType::OutputDevice);

    reporter.report(Error::new(ErrorKind::DeviceNotAvailable));

    assert!(shutdown.load(Ordering::SeqCst));
    let events = drain(&mut rx);
    assert_eq!(events.len(), 1);
    assert!(matches!(
        &events[0],
        StreamRecoveryEvent::DeviceError {
            device_type: AudioDeviceType::OutputDevice,
            ..
        }
    ));
}

#[test]
fn a_second_fatal_error_requests_no_second_rebuild() {
    let (reporter, _shutdown, mut rx) = reporter(AudioDeviceType::InputDevice);
    let clone = reporter.clone();

    reporter.report(Error::new(ErrorKind::DeviceNotAvailable));
    reporter.report(Error::new(ErrorKind::DeviceNotAvailable));
    clone.report(Error::new(ErrorKind::StreamInvalidated));

    assert_eq!(drain(&mut rx).len(), 1);
}
