use bvc_client_lib::audio::NoiseGateControl;
use common::structs::audio::NoiseGateSettings;

fn settings(release_rate: f32) -> NoiseGateSettings {
    NoiseGateSettings {
        release_rate,
        ..NoiseGateSettings::default()
    }
}

#[test]
fn settings_writes_change_the_generation() {
    let control = NoiseGateControl::new();
    let before = control.generation();

    control.set_settings(settings(300.0));

    assert_ne!(control.generation(), before);
    assert_eq!(control.settings(), settings(300.0));
}

#[test]
fn enabling_is_not_a_settings_change() {
    let control = NoiseGateControl::new();
    let before = control.generation();

    control.set_enabled(true);

    assert!(control.enabled());
    assert_eq!(control.generation(), before);
}

#[test]
fn tail_frames_has_a_floor_of_two() {
    assert_eq!(NoiseGateControl::tail_frames(&settings(10.0)), 2);
    assert_eq!(NoiseGateControl::tail_frames(&settings(150.0)), 8);
}
