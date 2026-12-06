use crate::harness::LegacyAuthority;

fn sans() -> Vec<String> {
    vec!["localhost".to_string(), "127.0.0.1".to_string()]
}

#[test]
fn a_legacy_ca_refuses_a_certificate_that_its_key_did_not_issue() {
    use bvc_server_lib::runtime::ca_store::LegacyCa;

    let (certificate, _key) = LegacyAuthority::generate(&sans());
    let (_other_certificate, other_key) = LegacyAuthority::generate(&sans());

    assert!(LegacyCa::new(certificate, other_key).is_err());
}

#[test]
fn a_root_ca_refuses_a_certificate_that_its_key_did_not_issue() {
    use bvc_server_lib::runtime::ca_cert::RootCertificate;
    use bvc_server_lib::runtime::ca_store::RootCa;

    let now = ::time::OffsetDateTime::now_utc();
    let (certificate, _key) = RootCertificate::generate(now).unwrap();
    let (_other_certificate, other_key) = RootCertificate::generate(now).unwrap();

    assert!(RootCa::new(certificate, other_key, now.unix_timestamp()).is_err());
}

mod generations {
    use super::sans;
    use crate::harness::{DatabaseFixture, LegacyAuthority};
    use bvc_server_lib::runtime::ca_cert::RootCertificate;
    use bvc_server_lib::runtime::ca_store::{CaDiskMaterial, CaGeneration};
    use bvc_server_lib::runtime::CaStore;
    use entity::certificate_authority;
    use sea_orm::{ActiveValue, EntityTrait, PaginatorTrait};
    use std::path::Path;
    use tempfile::TempDir;
    use ::time::{Duration, OffsetDateTime};

    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
    }

    // Writes a P-256 `ca.crt` and `ca.key`, as a deployment before the root existed has them.
    fn legacy_files(dir: &TempDir) -> (String, String) {
        LegacyAuthority::write_at(dir.path(), &sans(), now())
    }

    async fn row(db: &DatabaseFixture, id: i32) -> Option<certificate_authority::Model> {
        certificate_authority::Entity::find_by_id(id)
            .one(&db.connection)
            .await
            .expect("find")
    }

    fn superseded(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".superseded-"))
            .collect()
    }

    #[tokio::test]
    async fn a_fresh_install_has_only_the_ml_dsa_root() {
        let db = DatabaseFixture::create().await.expect("fixture");
        let dir = TempDir::new().unwrap();

        let imported =
            CaStore::import_legacy_from_disk(&db.connection, dir.path().to_str().unwrap(), now())
                .await
                .unwrap();
        assert!(!imported);
        CaStore::ensure_root(&db.connection, now()).await.unwrap();

        assert_eq!(row(&db, 2).await.unwrap().algorithm, "ml-dsa-87");
        assert!(row(&db, 1).await.is_none());
        assert!(CaStore::active_legacy(&db.connection).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn an_upgrade_imports_the_on_disk_p256_authority_as_row_one() {
        let db = DatabaseFixture::create().await.expect("fixture");
        let dir = TempDir::new().unwrap();
        let (_cert, key) = legacy_files(&dir);

        let imported =
            CaStore::import_legacy_from_disk(&db.connection, dir.path().to_str().unwrap(), now())
                .await
                .unwrap();
        assert!(imported);
        CaStore::ensure_root(&db.connection, now()).await.unwrap();

        let legacy = row(&db, 1).await.unwrap();
        assert_eq!(legacy.algorithm, "ecdsa-p256");
        assert_eq!(legacy.key_pem.as_deref(), Some(key.as_str()));
        assert!(row(&db, 2).await.is_some());
    }

    #[tokio::test]
    async fn a_second_boot_reuses_the_root() {
        let db = DatabaseFixture::create().await.expect("fixture");
        let first = CaStore::ensure_root(&db.connection, now()).await.unwrap();
        let later = now() + Duration::days(30);
        let second = CaStore::ensure_root(&db.connection, later).await.unwrap();

        assert_eq!(first.key_pem(), second.key_pem());
        assert_eq!(first.created_at(), second.created_at());
        assert_eq!(first.certificate_pem(), second.certificate_pem());
    }

    #[tokio::test]
    async fn the_root_is_resigned_with_the_same_key_in_its_last_year() {
        let db = DatabaseFixture::create().await.expect("fixture");
        let first = CaStore::ensure_root(&db.connection, now()).await.unwrap();
        let late = now() + Duration::days(3650 - 100);
        let second = CaStore::ensure_root(&db.connection, late).await.unwrap();

        assert_eq!(first.key_pem(), second.key_pem());
        assert_eq!(first.created_at(), second.created_at());
        assert_ne!(first.certificate_pem(), second.certificate_pem());
        assert_eq!(
            row(&db, 2).await.unwrap().certificate_pem,
            second.certificate_pem()
        );
        assert_eq!(row(&db, 2).await.unwrap().key_pem.as_deref(), Some(first.key_pem()));
    }

    async fn upgraded(dir: &TempDir) -> (DatabaseFixture, String, String) {
        let db = DatabaseFixture::create().await.expect("fixture");
        let (cert, key) = legacy_files(dir);
        assert!(
            CaStore::import_legacy_from_disk(&db.connection, dir.path().to_str().unwrap(), now())
                .await
                .unwrap()
        );
        (db, cert, key)
    }

    #[tokio::test]
    async fn retirement_clears_the_key_and_keeps_the_certificate() {
        let dir = TempDir::new().unwrap();
        let (db, _cert, _key) = upgraded(&dir).await;
        let before = row(&db, 1).await.unwrap().certificate_pem;

        CaStore::retire_legacy(&db.connection, now()).await.unwrap();

        let after = row(&db, 1).await.unwrap();
        assert_eq!(after.retired_at, Some(now().unix_timestamp()));
        assert!(after.key_pem.is_none());
        assert_eq!(after.certificate_pem, before);
        assert!(CaStore::active_legacy(&db.connection).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn retirement_is_idempotent() {
        let dir = TempDir::new().unwrap();
        let (db, _cert, _key) = upgraded(&dir).await;

        CaStore::retire_legacy(&db.connection, now()).await.unwrap();
        CaStore::retire_legacy(&db.connection, now() + Duration::days(5))
            .await
            .unwrap();

        assert_eq!(
            row(&db, 1).await.unwrap().retired_at,
            Some(now().unix_timestamp())
        );
    }

    #[tokio::test]
    async fn a_retired_authority_is_never_imported_again() {
        let dir = TempDir::new().unwrap();
        let (db, _cert, _key) = upgraded(&dir).await;
        CaStore::retire_legacy(&db.connection, now()).await.unwrap();

        // P-256 files reappear, for example from a restored backup.
        let again = TempDir::new().unwrap();
        legacy_files(&again);
        let imported = CaStore::import_legacy_from_disk(
            &db.connection,
            again.path().to_str().unwrap(),
            now() + Duration::days(20),
        )
        .await
        .unwrap();

        assert!(!imported);
        assert_eq!(row(&db, 1).await.unwrap().retired_at, Some(now().unix_timestamp()));
        assert!(row(&db, 1).await.unwrap().key_pem.is_none());
        assert_eq!(
            certificate_authority::Entity::find()
                .count(&db.connection)
                .await
                .unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn a_mismatched_root_row_is_refused() {
        let db = DatabaseFixture::create().await.expect("fixture");
        let (certificate, _key) = RootCertificate::generate(now()).unwrap();
        let (_other, other_key) = RootCertificate::generate(now()).unwrap();
        certificate_authority::Entity::insert(certificate_authority::ActiveModel {
            id: ActiveValue::Set(CaGeneration::Root.row_id()),
            certificate_pem: ActiveValue::Set(certificate),
            key_pem: ActiveValue::Set(Some(other_key)),
            algorithm: ActiveValue::Set("ml-dsa-87".to_string()),
            retired_at: ActiveValue::Set(None),
            created_at: ActiveValue::Set(now().unix_timestamp()),
            updated_at: ActiveValue::Set(now().unix_timestamp()),
        })
        .exec(&db.connection)
        .await
        .unwrap();

        assert!(CaStore::ensure_root(&db.connection, now()).await.is_err());
        assert_eq!(
            certificate_authority::Entity::find()
                .count(&db.connection)
                .await
                .unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn the_identity_certificate_is_the_legacy_one_when_it_exists() {
        let dir = TempDir::new().unwrap();
        let (db, _cert, _key) = upgraded(&dir).await;
        CaStore::ensure_root(&db.connection, now()).await.unwrap();
        let legacy = row(&db, 1).await.unwrap().certificate_pem;

        assert_eq!(CaStore::identity_certificate(&db.connection).await.unwrap(), legacy);
        CaStore::retire_legacy(&db.connection, now()).await.unwrap();
        assert_eq!(CaStore::identity_certificate(&db.connection).await.unwrap(), legacy);

        let fresh = DatabaseFixture::create().await.expect("fixture");
        let root = CaStore::ensure_root(&fresh.connection, now()).await.unwrap();
        assert_eq!(
            CaStore::identity_certificate(&fresh.connection).await.unwrap(),
            root.certificate_pem()
        );
    }

    #[tokio::test]
    async fn the_upgrade_overwrites_the_legacy_files_without_a_superseded_copy() {
        let dir = TempDir::new().unwrap();
        let (db, cert, key) = upgraded(&dir).await;
        let root = CaStore::ensure_root(&db.connection, now()).await.unwrap();
        let stored = row(&db, 1).await.unwrap();

        CaDiskMaterial::write_root(dir.path(), &root, Some(&stored.certificate_pem), stored.key_pem.as_deref())
            .unwrap();

        assert!(superseded(dir.path()).is_empty());
        let on_disk_key = std::fs::read_to_string(dir.path().join("ca.key")).unwrap();
        assert_eq!(on_disk_key, root.key_pem());
        assert_ne!(on_disk_key, key);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("ca.crt")).unwrap(),
            root.certificate_pem()
        );
        assert_ne!(root.certificate_pem(), cert);
    }

    #[tokio::test]
    async fn a_p256_key_left_on_disk_after_retirement_is_deleted_not_kept() {
        let dir = TempDir::new().unwrap();
        let (db, cert, key) = upgraded(&dir).await;
        let root = CaStore::ensure_root(&db.connection, now()).await.unwrap();
        CaStore::retire_legacy(&db.connection, now()).await.unwrap();
        let stored = row(&db, 1).await.unwrap();
        assert!(stored.key_pem.is_none());

        CaDiskMaterial::write_root(dir.path(), &root, Some(&stored.certificate_pem), None).unwrap();

        assert!(superseded(dir.path()).is_empty());
        let on_disk_key = std::fs::read_to_string(dir.path().join("ca.key")).unwrap();
        assert_eq!(on_disk_key, root.key_pem());
        assert_ne!(on_disk_key, key);
        assert_ne!(root.certificate_pem(), cert);
    }

    #[tokio::test]
    async fn an_unknown_displaced_file_is_still_preserved() {
        let dir = TempDir::new().unwrap();
        let db = DatabaseFixture::create().await.expect("fixture");
        let root = CaStore::ensure_root(&db.connection, now()).await.unwrap();
        std::fs::write(dir.path().join("ca.crt"), "something else").unwrap();
        std::fs::write(dir.path().join("ca.key"), "another thing").unwrap();

        CaDiskMaterial::write_root(dir.path(), &root, Some("legacy certificate"), Some("legacy key"))
            .unwrap();

        assert_eq!(superseded(dir.path()).len(), 2);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("ca.key")).unwrap(),
            root.key_pem()
        );
    }

    #[test]
    fn presented_paths_maps_ca_crt_to_server_crt() {
        let dir = TempDir::new().unwrap();
        let ca = dir.path().join("ca.crt");
        std::fs::write(&ca, "x").unwrap();
        let key = dir.path().join("ca.key");

        let (certificate, private_key, replaced) = CaDiskMaterial::presented_paths(
            ca.to_str().unwrap(),
            key.to_str().unwrap(),
            dir.path().to_str().unwrap(),
        );

        assert!(replaced);
        assert_eq!(Path::new(&certificate), dir.path().join("server.crt"));
        assert_eq!(Path::new(&private_key), dir.path().join("server.key"));
    }

    #[test]
    fn presented_paths_leaves_an_operator_certificate_alone() {
        let dir = TempDir::new().unwrap();
        let (certificate, private_key, replaced) = CaDiskMaterial::presented_paths(
            "/etc/ssl/operator.crt",
            "/etc/ssl/operator.key",
            dir.path().to_str().unwrap(),
        );

        assert!(!replaced);
        assert_eq!(certificate, "/etc/ssl/operator.crt");
        assert_eq!(private_key, "/etc/ssl/operator.key");
    }
}
