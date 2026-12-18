use std::sync::Arc;

use axum::Json;
use axum::extract::State;

use super::state::HttpState;
use crate::play::PlaySecondaryFreshness;

pub struct SecondaryRoutes;

impl SecondaryRoutes {
    /// How far each play-zone secondary is behind, by position. Empty without secondaries.
    pub async fn list(State(state): State<Arc<HttpState>>) -> Json<Vec<PlaySecondaryFreshness>> {
        Json(
            state
                .secondaries
                .as_ref()
                .map(|board| board.snapshot())
                .unwrap_or_default(),
        )
    }
}
