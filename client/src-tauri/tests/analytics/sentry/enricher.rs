use std::time::SystemTime;

use bvc_client_lib::PlatformId;
use std::sync::Arc;

use bvc_client_lib::analytics::sentry::{Scrubber, SentryEnricher};
use bvc_client_lib::analytics::{KnownIdentifiers, SessionContext};
use common::structs::game::Game;
use common::telemetry::Pseudonym;
use common::structs::app::DeviceInfo;
use sentry::protocol::{Context, DeviceContext, Event, Log, LogAttribute, LogLevel, OsContext};

fn android() -> DeviceInfo {
    DeviceInfo {
        os_name: "Android".to_string(),
        os_version: Some("16".to_string()),
        os_build: Some("36".to_string()),
        kernel_version: None,
        manufacturer: Some("OnePlus".to_string()),
        brand: Some("OnePlus".to_string()),
        model: Some("OnePlus 13".to_string()),
        model_id: Some("CPH2655".to_string()),
        family: None,
    }
}

fn log() -> Log {
    Log {
        level: LogLevel::Warn,
        body: "capture died".to_string(),
        trace_id: None,
        timestamp: SystemTime::now(),
        severity_number: None,
        attributes: Default::default(),
    }
}

fn attribute(log: &Log, key: &str) -> Option<String> {
    log.attributes
        .get(key)
        .and_then(|LogAttribute(value)| value.as_str().map(String::from))
}

#[test]
fn a_refreshed_platform_id_reaches_the_next_event() {
    let platform_id = PlatformId::new_shared("first".to_string());
    let enricher = enricher(platform_id.clone(), None);

    platform_id.set("second".to_string());
    let event = enricher.enrich_event(Event::default());

    assert_eq!(event.user.and_then(|u| u.id).as_deref(), Some("second"));
}

#[test]
fn no_user_is_reported_before_the_platform_id_is_known() {
    let enricher = enricher(PlatformId::new_shared(String::new()), None);

    assert!(enricher.enrich_event(Event::default()).user.is_none());
    assert!(enricher.enrich_log(log()).attributes.get("user.id").is_none());
}

#[test]
fn a_mobile_device_replaces_the_kernel_derived_os_and_keeps_the_arch() {
    let enricher = enricher(PlatformId::new_shared("id".to_string()), Some(android()));

    let mut event = Event::default();
    event.contexts.insert(
        "os".to_string(),
        OsContext {
            name: Some("Linux".to_string()),
            version: Some("6.12.58-android16-6".to_string()),
            kernel_version: Some("#1 SMP PREEMPT".to_string()),
            ..Default::default()
        }
        .into(),
    );
    event.contexts.insert(
        "device".to_string(),
        DeviceContext {
            arch: Some("aarch64".to_string()),
            ..Default::default()
        }
        .into(),
    );

    let event = enricher.enrich_event(event);

    let Some(Context::Os(os)) = event.contexts.get("os") else {
        panic!("os context missing");
    };
    assert_eq!(os.name.as_deref(), Some("Android"));
    assert_eq!(os.version.as_deref(), Some("16"));
    assert_eq!(os.kernel_version.as_deref(), Some("#1 SMP PREEMPT"));

    let Some(Context::Device(device)) = event.contexts.get("device") else {
        panic!("device context missing");
    };
    assert_eq!(device.model.as_deref(), Some("OnePlus 13"));
    assert_eq!(device.model_id.as_deref(), Some("CPH2655"));
    assert_eq!(device.arch.as_deref(), Some("aarch64"));
    assert_eq!(device.other.get("manufacturer"), Some(&"OnePlus".into()));
}

#[test]
fn a_mobile_log_overrides_the_cached_os_name() {
    let enricher = enricher(PlatformId::new_shared("id".to_string()), Some(android()));

    let mut entry = log();
    entry
        .attributes
        .insert("os.name".to_string(), LogAttribute("Linux".into()));

    let entry = enricher.enrich_log(entry);

    assert_eq!(attribute(&entry, "user.id").as_deref(), Some("id"));
    assert_eq!(attribute(&entry, "os.name").as_deref(), Some("Android"));
    assert_eq!(attribute(&entry, "os.version").as_deref(), Some("16"));
    assert_eq!(attribute(&entry, "device.manufacturer").as_deref(), Some("OnePlus"));
    assert_eq!(attribute(&entry, "device.model").as_deref(), Some("OnePlus 13"));
}

#[test]
fn desktop_keeps_what_the_sdk_detected() {
    let enricher = enricher(PlatformId::new_shared("id".to_string()), None);

    let mut entry = log();
    entry
        .attributes
        .insert("os.name".to_string(), LogAttribute("windows".into()));

    let entry = enricher.enrich_log(entry);

    assert_eq!(attribute(&entry, "os.name").as_deref(), Some("windows"));
    assert!(entry.attributes.get("device.model").is_none());
}

fn context() -> (Arc<SessionContext>, Arc<KnownIdentifiers>) {
    let pseudonym = Pseudonym::new_shared(b"bvc-test-key", "test");
    (
        SessionContext::new_shared(pseudonym.clone()),
        KnownIdentifiers::new_shared(pseudonym),
    )
}

fn enricher(platform_id: Arc<PlatformId>, device: Option<DeviceInfo>) -> SentryEnricher {
    let (session, known) = context();
    let pseudonym = session.pseudonym().clone();
    SentryEnricher::new(platform_id, device, session, Scrubber::new_shared(pseudonym, known))
}

fn tag(event: &Event<'static>, key: &str) -> Option<String> {
    event.tags.get(key).cloned()
}

#[test]
fn session_refs_reach_an_event_from_any_thread() {
    let (session, known) = context();
    let pseudonym = session.pseudonym().clone();
    let enricher = SentryEnricher::new(
        PlatformId::new_shared("id".to_string()),
        None,
        session.clone(),
        Scrubber::new_shared(pseudonym.clone(), known),
    );

    let writer = session.clone();
    std::thread::spawn(move || {
        writer.set_server(Some("play.example.com"));
        writer.set_player(Some(&Game::Minecraft), Some("Steve"));
    })
    .join()
    .unwrap();

    let event = enricher.enrich_event(Event::default());
    assert_eq!(tag(&event, "server_ref"), Some(pseudonym.server("play.example.com")));
    assert_eq!(tag(&event, "server_kind").as_deref(), Some("domain"));
    assert_eq!(tag(&event, "player_ref"), Some(pseudonym.player(&Game::Minecraft, "Steve")));
    assert_eq!(tag(&event, "session_id"), Some(session.session_id()));
    assert_eq!(tag(&event, "ref_key").as_deref(), Some("test"));

    let entry = enricher.enrich_log(log());
    assert_eq!(attribute(&entry, "server_ref"), Some(pseudonym.server("play.example.com")));
    assert_eq!(attribute(&entry, "server_kind").as_deref(), Some("domain"));
    assert_eq!(attribute(&entry, "player_ref"), Some(pseudonym.player(&Game::Minecraft, "Steve")));
    assert_eq!(attribute(&entry, "session_id"), Some(session.session_id()));
    assert_eq!(attribute(&entry, "ref_key").as_deref(), Some("test"));

    session.set_server(None);
    let event = enricher.enrich_event(Event::default());
    assert_eq!(tag(&event, "server_ref"), None);
    assert_eq!(tag(&event, "server_kind"), None);
}

// A log about another player or another server carries that one's reference from its field;
// the session's own values fill only what the event does not already say.
#[test]
fn a_field_reference_is_not_overwritten_by_the_session() {
    let (session, known) = context();
    let pseudonym = session.pseudonym().clone();
    session.set_player(Some(&Game::Minecraft), Some("Steve"));
    session.set_server(Some("a.example.com"));
    let enricher = SentryEnricher::new(
        PlatformId::new_shared("id".to_string()),
        None,
        session,
        Scrubber::new_shared(pseudonym.clone(), known),
    );

    let other_player = pseudonym.player(&Game::Minecraft, "Alex");
    let other_server = pseudonym.server("b.example.com");
    let mut entry = log();
    for (key, value) in [
        ("player_ref", other_player.clone()),
        ("server_ref", other_server.clone()),
        ("server_kind", "ipv4_private".to_string()),
    ] {
        entry.attributes.insert(key.to_string(), LogAttribute(value.into()));
    }
    let entry = enricher.enrich_log(entry);
    assert_eq!(attribute(&entry, "player_ref"), Some(other_player.clone()));
    assert_eq!(attribute(&entry, "server_ref"), Some(other_server.clone()));
    assert_eq!(attribute(&entry, "server_kind").as_deref(), Some("ipv4_private"));

    let mut event = Event::default();
    event.tags.insert("server_ref".to_string(), other_server.clone());
    let event = enricher.enrich_event(event);
    assert_eq!(tag(&event, "server_ref"), Some(other_server));
    assert_eq!(tag(&event, "player_ref"), Some(pseudonym.player(&Game::Minecraft, "Steve")));
}

#[test]
fn scrubbing_reaches_message_breadcrumbs_and_attributes() {
    let (session, known) = context();
    let pseudonym = session.pseudonym().clone();
    let server_ref = known.register_server("play.example.com");
    let player_ref = known.register_player(Some(&Game::Minecraft), "Steve").unwrap();
    let enricher = SentryEnricher::new(
        PlatformId::new_shared("id".to_string()),
        None,
        session,
        Scrubber::new_shared(pseudonym, known),
    );

    let leak = "https://play.example.com:8443/api failed for Steve";
    let scrubbed = format!("<url:{server_ref}> failed for <player:{player_ref}>");

    let mut event = Event::default();
    event.message = Some(leak.to_string());
    event.logentry = Some(sentry::protocol::LogEntry {
        message: leak.to_string(),
        params: Vec::new(),
    });
    event.exception.values.push(sentry::protocol::Exception {
        ty: "Error".to_string(),
        value: Some(leak.to_string()),
        ..Default::default()
    });
    let mut breadcrumb = sentry::protocol::Breadcrumb {
        message: Some(leak.to_string()),
        ..Default::default()
    };
    breadcrumb.data.insert("url".to_string(), leak.into());
    event.breadcrumbs.values.push(breadcrumb);
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("detail".to_string(), serde_json::Value::from(leak));
    event.contexts.insert("fields".to_string(), Context::Other(fields));

    let event = enricher.enrich_event(event);
    assert_eq!(event.message.as_deref(), Some(scrubbed.as_str()));
    assert_eq!(event.logentry.as_ref().map(|l| l.message.as_str()), Some(scrubbed.as_str()));
    assert_eq!(event.exception.values[0].value.as_deref(), Some(scrubbed.as_str()));
    assert_eq!(event.breadcrumbs.values[0].message.as_deref(), Some(scrubbed.as_str()));
    assert_eq!(event.breadcrumbs.values[0].data["url"], serde_json::json!(scrubbed));
    match event.contexts.get("fields") {
        Some(Context::Other(fields)) => assert_eq!(fields["detail"], serde_json::json!(scrubbed)),
        other => panic!("fields context lost: {other:?}"),
    }
    match event.contexts.get("refs") {
        Some(Context::Other(refs)) => {
            assert_eq!(refs["player_refs"], serde_json::json!([player_ref]));
            assert_eq!(refs["server_refs"], serde_json::json!([server_ref]));
        }
        other => panic!("refs context missing: {other:?}"),
    }

    let mut entry = log();
    entry.body = leak.to_string();
    entry
        .attributes
        .insert("error".to_string(), LogAttribute(leak.into()));
    entry.attributes.insert(
        "device_name".to_string(),
        LogAttribute("Headphones (Alex's AirPods)".into()),
    );
    let entry = enricher.enrich_log(entry);
    assert_eq!(entry.body, scrubbed);
    assert_eq!(attribute(&entry, "error"), Some(scrubbed.clone()));
    assert_eq!(
        attribute(&entry, "device_name").as_deref(),
        Some("Headphones (<name>'s AirPods)")
    );
    assert_eq!(attribute(&entry, "player_refs"), Some(player_ref));
    assert_eq!(attribute(&entry, "server_refs"), Some(server_ref));
}
