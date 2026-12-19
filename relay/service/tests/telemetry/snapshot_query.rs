//! The registry's live counts, from seeded tables.

use bvc_relay_service::db::Db;
use bvc_relay_service::telemetry::{
    RegistryReportTask, RegistrySnapshotQuery, RegistryTelemetry,
};
use sea_orm::{ConnectionTrait, DatabaseConnection};

const NOW: i64 = 2_000_000_000;
const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;

async fn seeded() -> DatabaseConnection {
    let conn = Db::connect("sqlite::memory:").await.expect("connects");
    let statements = [
        // Held names checked in 1 h, 3 d and 10 d ago, and one released.
        format!("INSERT INTO play_name (node_id, name, claimed_from, created_at, checked_in_at) VALUES ('node-a', 'a', '203.0.113.1', 0, {})", NOW - HOUR),
        format!("INSERT INTO play_name (node_id, name, claimed_from, created_at, checked_in_at) VALUES ('node-b', 'b', '203.0.113.2', 0, {})", NOW - 3 * DAY),
        format!("INSERT INTO play_name (node_id, name, claimed_from, created_at, checked_in_at) VALUES ('node-c', 'c', '203.0.113.3', 0, {})", NOW - 10 * DAY),
        format!("INSERT INTO play_name (node_id, name, claimed_from, created_at, checked_in_at, released_at) VALUES ('node-d', 'd', '203.0.113.4', 0, {}, {})", NOW - HOUR, NOW - HOUR),
        // node-a: an expired and a valid certificate. node-b: only an unsigned request.
        // node-c: a certificate from before expiry was recorded.
        format!("INSERT INTO play_issuance (node_id, issued_at, succeeded, not_after) VALUES ('node-a', 0, 1, {})", NOW - DAY),
        format!("INSERT INTO play_issuance (node_id, issued_at, succeeded, not_after) VALUES ('node-a', 0, 1, {})", NOW + DAY),
        format!("INSERT INTO play_issuance (node_id, issued_at, succeeded, not_after) VALUES ('node-b', 0, 0, {})", NOW + DAY),
        "INSERT INTO play_issuance (node_id, issued_at, succeeded, not_after) VALUES ('node-c', 0, 1, NULL)".to_string(),
        "INSERT INTO registration (node_id, name, discord_user_id, state, entitlement_ok, validation_failures, created_at) VALUES ('enrolled-1', 'one', 'd1', 'active', 1, 0, 0)".to_string(),
        "INSERT INTO registration (node_id, name, discord_user_id, state, entitlement_ok, validation_failures, created_at) VALUES ('enrolled-2', 'two', 'd2', 'revoked', 1, 0, 0)".to_string(),
    ];
    for statement in statements {
        conn.execute_unprepared(&statement).await.expect("seeds");
    }
    conn
}

#[tokio::test]
async fn snapshot_counts_seeded_tables() {
    let conn = seeded().await;

    let snapshot = RegistrySnapshotQuery::run(&conn, NOW).await.expect("queries");

    assert_eq!(snapshot.play_names_held, 3);
    assert_eq!(snapshot.enrolled_names_held, 1);
    assert_eq!(snapshot.play_certificates_valid, 1);
    assert_eq!(snapshot.play_nodes_checked_in_24h, 1);
    assert_eq!(snapshot.play_nodes_checked_in_7d, 2);
}

#[tokio::test]
async fn a_report_sends_usage_then_snapshot_under_the_registry_id() {
    let conn = seeded().await;
    let telemetry = RegistryTelemetry::new_recording();
    telemetry.usage().certificate_signed();

    let board = bvc_relay_service::play::PlayFreshnessBoard::new(1);
    board.record(0, 10, Some(7), std::time::Instant::now());

    RegistryReportTask::report(&telemetry, &conn, Some(&board)).await;

    let recorded = telemetry.recorded();
    let names: Vec<&str> = recorded.iter().map(|event| event.event.as_str()).collect();
    assert_eq!(names, vec!["Registry::Usage", "Registry::Snapshot"]);
    assert!(recorded.iter().all(|event| event.distinct_id.starts_with("registry:")));
    let usage = serde_json::to_value(&recorded[0].properties).expect("serializes");
    assert_eq!(usage["certificates_signed"], 1);
    assert_eq!(usage["$process_person_profile"], false);
    assert_eq!(telemetry.usage().take().certificates_signed, 0, "a report resets the counts");
    let snapshot = serde_json::to_value(&recorded[1].properties).expect("serializes");
    assert_eq!(snapshot["secondaries"][0]["index"], 0);
    assert_eq!(snapshot["secondaries"][0]["serial_lag"], 3);
}
