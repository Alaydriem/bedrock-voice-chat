use bvc_client_lib::audio::InputLevelPeak;
use common::structs::audio::InputLevel;

#[test]
fn merge_keeps_the_louder_level_and_any_open_gate() {
    let merged = InputLevelPeak::merge(
        Some(InputLevel {
            rms: 0.5,
            gate_open: false,
        }),
        InputLevel {
            rms: 0.3,
            gate_open: true,
        },
    );

    assert_eq!(merged.rms, 0.5);
    assert!(merged.gate_open);
}

#[test]
fn merge_takes_a_louder_level_whole() {
    let merged = InputLevelPeak::merge(
        Some(InputLevel {
            rms: 0.3,
            gate_open: true,
        }),
        InputLevel {
            rms: 0.5,
            gate_open: false,
        },
    );

    assert_eq!(merged.rms, 0.5);
    assert!(!merged.gate_open);
}
