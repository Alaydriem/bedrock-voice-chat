use bvc_server_lib::http::pool::{AppDb, AppDbConfig};
use sea_orm::ConnectionTrait;

fn figment_for(url: String) -> rocket::figment::Figment {
    rocket::Config::figment().merge((
        "databases.app",
        AppDbConfig {
            url,
            min_connections: None,
            max_connections: 1,
            connect_timeout: 1,
            idle_timeout: None,
            sqlx_logging: false,
        },
    ))
}

#[tokio::test]
async fn ignite_fails_when_the_database_cannot_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("dir").join("db.sqlite");
    let url = format!("sqlite://{}?mode=ro", path.to_string_lossy().replace('\\', "/"));

    let result = rocket::custom(figment_for(url))
        .attach(AppDb::init())
        .ignite()
        .await;

    let error = result.expect_err("ignite must fail");
    assert!(matches!(
        error.kind(),
        rocket::error::ErrorKind::FailedFairings(_)
    ));
}

#[tokio::test]
async fn ignite_manages_an_open_connection() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.sqlite");
    let url = format!("sqlite://{}?mode=rwc", path.to_string_lossy().replace('\\', "/"));

    let rocket = rocket::custom(figment_for(url))
        .attach(AppDb::init())
        .ignite()
        .await
        .expect("ignite with a writable database");

    assert!(AppDb::fetch(&rocket).unwrap().conn().ping().await.is_ok());
}
