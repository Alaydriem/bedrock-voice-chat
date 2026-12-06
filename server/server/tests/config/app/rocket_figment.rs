use bvc_server_lib::config::ApplicationConfig;

#[test]
fn the_rocket_figment_extracts_for_every_log_level() {
    let bind: std::net::SocketAddr = "127.0.0.1:0".parse().unwrap();
    let dir = tempfile::tempdir().expect("temp dir");

    for level in ["trace", "debug", "info", "warn", "error", "off", "nonsense"] {
        let mut config = ApplicationConfig::default();
        config.log.level = level.to_string();
        config.database.scheme = "sqlite".into();
        config.database.database = dir.path().join("t.sqlite3").to_string_lossy().into_owned();

        let figment = config
            .get_plain_rocket_config(bind)
            .unwrap_or_else(|e| panic!("figment for {level}: {e}"));

        assert!(
            figment.extract::<rocket::Config>().is_ok(),
            "{level}"
        );
    }
}
