use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum PlayIssuance {
    Table,
    Succeeded,
    NotAfter,
}

// Rows written before this step were requests admitted to the CA, most of which signed.
// They read as succeeded, with an unknown expiry, so they count as issued but never as a
// certificate that is still valid.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(PlayIssuance::Table)
                    .add_column(
                        ColumnDef::new(PlayIssuance::Succeeded)
                            .boolean()
                            .not_null()
                            .default(true),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(PlayIssuance::Table)
                    .add_column(ColumnDef::new(PlayIssuance::NotAfter).big_integer().null())
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(PlayIssuance::Table)
                    .drop_column(PlayIssuance::NotAfter)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(PlayIssuance::Table)
                    .drop_column(PlayIssuance::Succeeded)
                    .to_owned(),
            )
            .await
    }
}
