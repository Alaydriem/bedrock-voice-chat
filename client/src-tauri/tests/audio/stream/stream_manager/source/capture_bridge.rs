use bvc_client_lib::audio::CaptureBridge;
use rodio::cpal::SampleFormat;

#[test]
fn i24_is_not_a_capture_format() {
    assert!(CaptureBridge::supports(SampleFormat::F32));
    assert!(CaptureBridge::supports(SampleFormat::I16));

    assert!(!CaptureBridge::supports(SampleFormat::I24));
    assert!(!CaptureBridge::supports(SampleFormat::U8));
}

#[test]
fn convert_reuses_its_buffer() {
    let mut bridge = CaptureBridge::new();

    assert_eq!(bridge.convert(&[i16::MAX; 4]).len(), 4);
    assert_eq!(bridge.convert(&[0i16; 2]), &[0.0, 0.0]);
}
