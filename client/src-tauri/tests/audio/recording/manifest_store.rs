use bvc_client_lib::audio::recording::ManifestStore;
use common::structs::recording::SessionManifest;
use tempfile::TempDir;

const SESSION: &str = "0193d1f2-session";

fn manifest() -> SessionManifest {
    SessionManifest {
        session_id: SESSION.to_string(),
        start_timestamp: 1_700_000_000_000,
        end_timestamp: Some(1_700_000_060_000),
        duration_ms: Some(60_000),
        emitter_player: "Alaydriem".to_string(),
        participants: vec!["Alaydriem".to_string()],
        jukebox_participants: Vec::new(),
        created_at: "1700000000".to_string(),
        recording_version: None,
        name: None,
    }
}

#[test]
fn renaming_a_recording_leaves_no_temporary_file() {
    let dir = TempDir::new().expect("temp dir");
    let session_dir = dir.path().join(SESSION);
    std::fs::create_dir_all(&session_dir).expect("session dir");
    let manifest_path = session_dir.join("session.json");
    std::fs::write(
        &manifest_path,
        serde_json::to_string(&manifest()).expect("serialise"),
    )
    .expect("write session.json");

    ManifestStore::rename(dir.path(), SESSION, "  Raid night  ").expect("rename");

    let renamed: SessionManifest =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).expect("read"))
            .expect("parse");
    assert_eq!(renamed.name.as_deref(), Some("Raid night"));
    assert!(!session_dir.join("session.json.tmp").exists());
}
