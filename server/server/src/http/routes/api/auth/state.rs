use common::curia;
use crate::http::guards::PlayerGuard;
use std::sync::Arc;

use crate::http::openapi::CustomJsonResponse;
use common::response::auth::AuthStateResponse;
use common::structs::permission::ServerPermissions;
use entity::player;
use rocket::State;
use rocket_okapi::openapi;
use sea_orm::{ActiveModelTrait, ActiveValue};

use crate::config::Permissions;
use crate::http::pool::Db;
use crate::services::{CaRotationService, CertificateService, PermissionService};
use crate::stream::quic::CacheManager;

/// Return the state of an in-progress sign-in flow.
#[openapi(tag = "Identity")]
#[get("/auth/state")]
pub async fn auth_state(
    guard: PlayerGuard,
    db: Db<'_>,
    cert_service: &State<Arc<CertificateService>>,
    ca_rotation: &State<Arc<CaRotationService>>,
    perm_config: &State<Permissions>,
    cache_manager: &State<CacheManager>,
) -> CustomJsonResponse<AuthStateResponse> {
    let conn = db.into_inner();

    let player_model = guard.player.clone();

    // Clean stale channel memberships
    if let Some(ref gt) = player_model.gamertag {
        if let Err(e) = cache_manager
            .remove_player(&player_model.game.membership_key(gt))
            .await
        {
            curia::error!("Failed to clean stale memberships for {}: {}", gt, e);
        }
    }

    let perm_service = PermissionService::new(perm_config.defaults.clone());
    let allowed = perm_service.evaluate_all(conn, player_model.id).await;

    let needs_rotation =
        cert_service.needs_refresh(&player_model, Some(&guard.presented_certificate));

    let (certificate, certificate_key) = if needs_rotation {
        let gt = player_model
            .gamertag
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let game = player_model.game.clone();

        match cert_service.sign_player_cert(&gt, &game) {
            Ok((cert, key)) => {
                let cert_pem = cert.pem();
                let key_pem = key.serialize_pem();

                let mut active: player::ActiveModel = player_model.into();
                active.certificate = ActiveValue::Set(cert_pem.clone());
                active.certificate_key = ActiveValue::Set(key_pem.clone());
                if let Err(e) = active.update(conn).await {
                    curia::error!("Failed to update player certificate: {}", e);
                    (None, None)
                } else {
                    curia::info!("Re-issued certificate for player {}", gt);
                    (Some(cert_pem), Some(key_pem))
                }
            }
            Err(e) => {
                curia::error!("Failed to re-issue certificate: {}", e);
                (None, None)
            }
        }
    } else {
        (None, None)
    };

    CustomJsonResponse::ok(AuthStateResponse {
        server_permissions: ServerPermissions { allowed },
        certificate,
        certificate_key,
        certificate_ca: ca_rotation.material().state_certificate_ca(),
    })
}
