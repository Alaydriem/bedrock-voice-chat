use sea_orm::{ColumnTrait, ConnectionTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QuerySelect};

use super::RegistrySnapshot;
use crate::entity::{RegistrationState, play_issuance, play_name, registration};

/// Reads the registry's live counts from its tables.
pub struct RegistrySnapshotQuery;

impl RegistrySnapshotQuery {
    const DAY_SECONDS: i64 = 24 * 60 * 60;

    pub async fn run<C: ConnectionTrait>(conn: &C, now: i64) -> Result<RegistrySnapshot, DbErr> {
        let held = || play_name::Entity::find().filter(play_name::Column::ReleasedAt.is_null());

        let play_names_held = held().count(conn).await?;
        let play_nodes_checked_in_24h = held()
            .filter(play_name::Column::CheckedInAt.gte(now - Self::DAY_SECONDS))
            .count(conn)
            .await?;
        let play_nodes_checked_in_7d = held()
            .filter(play_name::Column::CheckedInAt.gte(now - 7 * Self::DAY_SECONDS))
            .count(conn)
            .await?;

        let enrolled_names_held = registration::Entity::find()
            .filter(registration::Column::State.eq(RegistrationState::Active.as_str()))
            .count(conn)
            .await?;

        // A node with any unexpired signed certificate holds a valid one; its latest
        // issuance is the one that expires last.
        let play_certificates_valid = play_issuance::Entity::find()
            .select_only()
            .column(play_issuance::Column::NodeId)
            .distinct()
            .filter(play_issuance::Column::Succeeded.eq(true))
            .filter(play_issuance::Column::NotAfter.gt(now))
            .count(conn)
            .await?;

        Ok(RegistrySnapshot {
            play_names_held,
            enrolled_names_held,
            play_certificates_valid,
            play_nodes_checked_in_24h,
            play_nodes_checked_in_7d,
            secondaries: Vec::new(),
        })
    }
}
