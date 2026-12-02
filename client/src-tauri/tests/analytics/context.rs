use bvc_client_lib::analytics::AnalyticsContext;
use common::Game;
use common::telemetry::Pseudonym;

fn pseudonym() -> std::sync::Arc<Pseudonym> {
    Pseudonym::new_shared(b"test", "test")
}

#[test]
fn server_set_on_another_thread_is_read_here() {
    let p = pseudonym();
    let ctx = AnalyticsContext::new_shared(p.clone());
    let other = ctx.clone();
    std::thread::spawn(move || {
        other.set_server(Some("https://play.example.com:8443".to_string()));
    })
    .join()
    .unwrap();

    assert_eq!(
        ctx.server_ref(),
        Some(p.server("https://play.example.com:8443"))
    );
    assert_eq!(ctx.server_kind(), Some("domain"));
}

#[test]
fn player_ref_follows_the_player() {
    let ctx = AnalyticsContext::new_shared(pseudonym());
    assert!(ctx.player_ref().is_none());
    ctx.set_player(&Game::Minecraft, "Steve");
    assert!(ctx.player_ref().is_some());
    ctx.clear_player();
    assert!(ctx.player_ref().is_none());
}

#[test]
fn session_id_is_stable() {
    let ctx = AnalyticsContext::new_shared(pseudonym());
    assert!(!ctx.session_id().is_empty());
    assert_eq!(ctx.session_id(), ctx.session_id());
}
