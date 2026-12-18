use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "play_issuance")]
pub struct Model {
    // One row per certificate request admitted to the CA; the per-node daily limit
    // counts them, signed or not.
    #[sea_orm(primary_key)]
    pub id: i64,
    pub node_id: String,
    pub issued_at: i64,
    // Set once the CA has signed. False for a request that failed after admission.
    pub succeeded: bool,
    // The leaf's notAfter, Unix seconds. Unknown on rows written before it was recorded.
    pub not_after: Option<i64>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
