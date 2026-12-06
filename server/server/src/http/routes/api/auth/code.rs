use common::curia;
use std::sync::Arc;

use common::{request::CodeLoginRequest, response::LoginResponse};
use rocket::{State, http::Status, serde::json::Json};
use rocket_okapi::openapi;

use crate::config::{Permissions, Server};
use crate::http::openapi::JsonMessageResponse;
use crate::http::pool::Db;
use crate::services::{AuthError, AuthService, CertificateService, CodeLoginError};

/// Redeem a one-time login code for an mTLS certificate bundle.
///
/// The non-interactive sign-in path, used by `bvc login`. Always enabled.
#[openapi(tag = "Authentication")]
#[post("/auth/code", data = "<payload>")]
pub async fn code_authenticate(
    db: Db<'_>,
    payload: Json<CodeLoginRequest>,
    config: &State<Server>,
    cert_service: &State<Arc<CertificateService>>,
    perm_config: &State<Permissions>,
    revocations: &State<Arc<crate::services::CertificateRevocationService>>,
) -> JsonMessageResponse<LoginResponse> {
    let conn = db.into_inner();

    match AuthService::login_with_code(
        conn,
        &payload.0,
        config.inner(),
        cert_service.inner(),
        revocations.inner().as_ref(),
        perm_config.defaults.clone(),
    )
    .await
    {
        Ok(response) => JsonMessageResponse::new(Status::Ok, Some(response), None),
        Err(e) => {
            curia::error!("Code login failed: {}", e);
            let message = match &e {
                CodeLoginError::Auth(AuthError::ProtocolMismatch { .. }) => Some(e.to_string()),
                _ => None,
            };
            JsonMessageResponse::new(e.to_status(), None, message)
        }
    }
}
