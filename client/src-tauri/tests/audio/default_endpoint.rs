use bvc_client_lib::audio::DefaultEndpoint;

const THREAD_MODE: &str = "Failed to get audio client: Cannot change thread mode after it is set. \
    (os error -2147417850)";
const IN_USE: &str = "Failed to initialize audio client (os error -2004287478)";

#[test]
fn a_working_default_is_kept() {
    let chosen = DefaultEndpoint::choose("default", |_| Ok(()), |_| panic!("the ID is not needed"));

    assert_eq!(chosen, ("default", false));
}

#[test]
fn a_thread_mode_conflict_uses_the_id() {
    let chosen = DefaultEndpoint::choose("default", |_| Err(THREAD_MODE.into()), |_| Some("by id"));

    assert_eq!(chosen, ("by id", true));
}

#[test]
fn another_error_keeps_the_default() {
    let chosen = DefaultEndpoint::choose(
        "default",
        |_| Err(IN_USE.into()),
        |_| panic!("only the thread mode conflict uses the ID"),
    );

    assert_eq!(chosen, ("default", false));
}

#[test]
fn an_unknown_id_keeps_the_default() {
    let chosen = DefaultEndpoint::choose("default", |_| Err(THREAD_MODE.into()), |_| None);

    assert_eq!(chosen, ("default", false));
}
