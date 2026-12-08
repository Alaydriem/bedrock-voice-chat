use bvc_client_lib::audio::StreamMetadataStore;
use common::structs::audio::StreamMetadata;

#[test]
fn record_keeps_the_last_value() {
    let store = StreamMetadataStore::new_shared();

    store.record(&StreamMetadata::PanningIntensity(0.2));
    store.record(&StreamMetadata::PanningIntensity(0.9));

    assert_eq!(store.panning_intensity(), Some(0.9));
}

#[test]
fn a_write_leaves_other_keys_alone() {
    let store = StreamMetadataStore::new_shared();

    store.record(&StreamMetadata::CurrentPlayer("Alaydriem".to_string()));
    store.record(&StreamMetadata::JukeboxGain(0.5));

    assert_eq!(store.current_player().as_deref(), Some("Alaydriem"));
    assert_eq!(store.jukebox_gain(), Some(0.5));
}
