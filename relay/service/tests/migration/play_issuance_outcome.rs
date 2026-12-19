use bvc_relay_service::entity::play_issuance;
use bvc_relay_service::migration::Migrator;
use sea_orm::{ConnectOptions, ConnectionTrait, EntityTrait};
use sea_orm_migration::MigratorTrait;

// Issuances recorded before the registry knew success or expiry count as issued, and never
// as a certificate still valid.
#[tokio::test]
async fn existing_rows_read_as_succeeded_with_unknown_expiry() {
    let mut options = ConnectOptions::new("sqlite::memory:".to_string());
    options.max_connections(1).sqlx_logging(false);
    let conn = sea_orm::Database::connect(options).await.expect("connects");

    Migrator::up(&conn, Some(6))
        .await
        .expect("migrations up to the port step run");
    conn.execute_unprepared(
        "INSERT INTO play_issuance (node_id, issued_at) VALUES ('node-a', 1700000000)",
    )
    .await
    .expect("a row inserts under the old schema");

    Migrator::up(&conn, None)
        .await
        .expect("the outcome migration runs");

    let row = play_issuance::Entity::find()
        .one(&conn)
        .await
        .expect("the row loads")
        .expect("the row survives");
    assert!(row.succeeded);
    assert_eq!(row.not_after, None);
}
