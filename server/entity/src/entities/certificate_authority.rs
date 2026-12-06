use sea_orm::entity::prelude::*;

/// The deployment's certificate authority.
///
/// Row 1 is the generation 1 P-256 CA, retired 15 days after row 2 exists. Row 2 is the
/// generation 2 ML-DSA-87 root. Neither key is ever replaced. `key_pem` is cleared when a row
/// is retired.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "certificate_authority")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub certificate_pem: String,
    pub key_pem: Option<String>,
    pub algorithm: String,
    pub retired_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
