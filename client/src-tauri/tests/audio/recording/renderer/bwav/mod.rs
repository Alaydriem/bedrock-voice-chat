mod time_reference;

use bvc_client_lib::audio::recording::renderer::AudioFormatRenderer;
use bwavfile::WaveReader;
use common::structs::AudioFormat;
use common::structs::recording::player::PlayerMetadata;
use common::structs::recording::{
    InputRecordingHeader, RecordingHeader, RecordingTrack, TrackKind,
};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const SAMPLE_RATE: u32 = 48_000;
// Ends in .640, so a start cut to whole seconds is visible.
const SESSION_START_MS: u64 = 1_753_732_440_640;

/// One WAL segment that holds a single 20 ms packet of silence.
fn write_segment(session: &Path, key: &str, relative_timestamp_ms: u64) {
    let header = RecordingHeader::Input(InputRecordingHeader {
        sample_rate: SAMPLE_RATE,
        channels: 1,
        relative_timestamp_ms: Some(relative_timestamp_ms),
        emitter_metadata: PlayerMetadata {
            player_data: None,
            spatial: None,
            gain_settings: None,
        },
    })
    .to_bytes()
    .expect("header");
    let packet = opus2::Encoder::new(
        SAMPLE_RATE,
        opus2::Channels::Mono,
        opus2::Application::Audio,
    )
    .expect("encoder")
    .encode_vec_float(&[0.0; 960], 4000)
    .expect("packet");

    let mut segment = b"NANORC".to_vec();
    segment.extend((header.len() as u16).to_le_bytes());
    segment.extend(header);
    segment.extend((packet.len() as u64).to_le_bytes());
    segment.extend(packet);

    fs::write(
        session.join("wal").join(format!("{key}-9f2c-0.log")),
        segment,
    )
    .expect("segment");
}

/// Exports the keys as one WAV file and reads `time_reference` back from it.
async fn exported_time_reference(keys: &[(&str, u64)]) -> u64 {
    let dir = TempDir::new().expect("temp dir");
    fs::create_dir_all(dir.path().join("wal")).expect("wal dir");
    let manifest = serde_json::json!({
        "session_id": "01J8Z9",
        "start_timestamp": SESSION_START_MS,
        "end_timestamp": null,
        "duration_ms": null,
        "emitter_player": "Alaydriem",
        "participants": [],
        "created_at": "1753732440",
    });
    fs::write(dir.path().join("session.json"), manifest.to_string()).expect("manifest");
    for (key, relative_timestamp_ms) in keys {
        write_segment(dir.path(), key, *relative_timestamp_ms);
    }

    let track = RecordingTrack {
        keys: keys.iter().map(|(key, _)| key.to_string()).collect(),
        display: "Alaydriem".to_string(),
        kind: TrackKind::Player,
    };
    let output = dir.path().join("track.wav");
    AudioFormat::Bwav
        .render_track(dir.path(), &track, &output, None)
        .await
        .expect("export");

    WaveReader::open(&output)
        .expect("wav")
        .broadcast_extension()
        .expect("bext chunk")
        .expect("bext metadata")
        .time_reference
}

// UTC offsets are whole seconds, so the part below one second is the same in every time zone
// this can run in.
fn samples_into_the_second(time_reference: u64) -> u64 {
    time_reference % u64::from(SAMPLE_RATE)
}

#[tokio::test]
async fn a_player_track_keeps_the_milliseconds_of_its_first_packet() {
    let at_start = exported_time_reference(&[("Alaydriem", 0)]).await;
    let later = exported_time_reference(&[("Alaydriem", 250)]).await;

    assert_eq!(samples_into_the_second(at_start), 640 * 48);
    assert_eq!(later - at_start, 12_000);
}

#[tokio::test]
async fn a_mixed_track_keeps_the_milliseconds_of_its_first_sound() {
    let mixed = exported_time_reference(&[("rain", 250), ("sting", 500)]).await;

    assert_eq!(samples_into_the_second(mixed), 890 * 48);
}
