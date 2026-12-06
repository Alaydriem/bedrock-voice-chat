use anyhow::Result;
use bvc_server_lib::services::CertificateService;
use common::Game;
use entity::player;
use sea_orm::{ActiveModelTrait, ActiveValue, DatabaseConnection};

pub struct PlayerFixture;

impl PlayerFixture {
    pub async fn insert(
        db: &DatabaseConnection,
        cert_service: &CertificateService,
        gamertag: &str,
        game: &Game,
    ) -> Result<player::Model> {
        let (cert, key) = cert_service.sign_player_cert(gamertag, game)?;
        Self::insert_with_certificate(db, gamertag, game, cert.pem(), key.serialize_pem()).await
    }

    pub async fn insert_with_certificate(
        db: &DatabaseConnection,
        gamertag: &str,
        game: &Game,
        certificate: String,
        key: String,
    ) -> Result<player::Model> {
        let now = chrono::Utc::now().timestamp();
        let active = player::ActiveModel {
            id: ActiveValue::NotSet,
            gamertag: ActiveValue::Set(Some(gamertag.to_string())),
            gamerpic: ActiveValue::Set(None),
            certificate: ActiveValue::Set(certificate),
            certificate_key: ActiveValue::Set(key),
            banished: ActiveValue::Set(false),
            created_at: ActiveValue::Set(now),
            updated_at: ActiveValue::Set(now),
            game: ActiveValue::Set(game.clone()),
        };
        Ok(active.insert(db).await?)
    }
}
