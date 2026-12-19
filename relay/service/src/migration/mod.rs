pub use sea_orm_migration::prelude::*;

mod m20260824_000001_registry;
mod m20260825_000001_claim;
mod m20260825_000002_storage;
mod m20261025_000001_check_in;
mod m20261031_000001_play_name;
mod m20261109_000001_play_name_port;
mod m20261217_000001_play_issuance_outcome;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20260824_000001_registry::Migration),
            Box::new(m20260825_000001_claim::Migration),
            Box::new(m20260825_000002_storage::Migration),
            Box::new(m20261025_000001_check_in::Migration),
            Box::new(m20261031_000001_play_name::Migration),
            Box::new(m20261109_000001_play_name_port::Migration),
            Box::new(m20261217_000001_play_issuance_outcome::Migration),
        ]
    }
}
