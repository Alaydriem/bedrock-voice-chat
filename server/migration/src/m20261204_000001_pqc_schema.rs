use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::DbBackend;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // SQLite takes one alteration per statement.
        manager
            .alter_table(
                Table::alter()
                    .table(Player::Table)
                    .drop_column(Player::Keypair)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Player::Table)
                    .drop_column(Player::Signature)
                    .to_owned(),
            )
            .await?;

        match manager.get_database_backend() {
            DbBackend::Sqlite => Self::rebuild_authority_table(manager).await,
            _ => Self::alter_authority_table(manager).await,
        }
    }

    // SQLite runs migrations without a transaction unless asked. A crash part-way through the
    // rebuild must roll back, or the step cannot be run again.
    fn use_transaction(&self) -> Option<bool> {
        Some(true)
    }
}

impl Migration {
    // SQLite cannot make a column nullable in place, so the table is rebuilt and the existing
    // row is carried over as the P-256 authority.
    async fn rebuild_authority_table(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
        let create = Table::create()
            .table(CertificateAuthorityPqc::Table)
            .col(
                ColumnDef::new(CertificateAuthority::Id)
                    .integer()
                    .not_null()
                    .primary_key(),
            )
            .col(
                ColumnDef::new(CertificateAuthority::CertificatePem)
                    .text()
                    .not_null(),
            )
            .col(ColumnDef::new(CertificateAuthority::KeyPem).text().null())
            .col(
                ColumnDef::new(CertificateAuthority::Algorithm)
                    .text()
                    .not_null(),
            )
            .col(
                ColumnDef::new(CertificateAuthority::RetiredAt)
                    .big_integer()
                    .null(),
            )
            .col(
                ColumnDef::new(CertificateAuthority::CreatedAt)
                    .big_integer()
                    .not_null(),
            )
            .col(
                ColumnDef::new(CertificateAuthority::UpdatedAt)
                    .big_integer()
                    .not_null(),
            )
            .to_owned();
        let drop = Table::drop().table(CertificateAuthority::Table).to_owned();
        let rename = Table::rename()
            .table(CertificateAuthorityPqc::Table, CertificateAuthority::Table)
            .to_owned();

        // One batch, so every step runs on the same connection. A pool hands separate
        // statements to separate connections.
        let batch = format!(
            "{}; \
             INSERT INTO certificate_authority_pqc \
             (id, certificate_pem, key_pem, algorithm, retired_at, created_at, updated_at) \
             SELECT id, certificate_pem, key_pem, 'ecdsa-p256', NULL, created_at, updated_at \
             FROM certificate_authority; \
             {}; \
             {}",
            create.to_string(SqliteQueryBuilder),
            drop.to_string(SqliteQueryBuilder),
            rename.to_string(SqliteQueryBuilder),
        );

        manager.get_connection().execute_unprepared(&batch).await?;
        Ok(())
    }

    async fn alter_authority_table(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(CertificateAuthority::Table)
                    .add_column(
                        ColumnDef::new(CertificateAuthority::Algorithm)
                            .text()
                            .null(),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared("UPDATE certificate_authority SET algorithm = 'ecdsa-p256'")
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(CertificateAuthority::Table)
                    .modify_column(
                        ColumnDef::new(CertificateAuthority::Algorithm)
                            .text()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(CertificateAuthority::Table)
                    .add_column(
                        ColumnDef::new(CertificateAuthority::RetiredAt)
                            .big_integer()
                            .null(),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(CertificateAuthority::Table)
                    .modify_column(ColumnDef::new(CertificateAuthority::KeyPem).text().null())
                    .to_owned(),
            )
            .await
    }
}

#[derive(Iden)]
enum Player {
    Table,
    Keypair,
    Signature,
}

#[derive(Iden)]
enum CertificateAuthority {
    Table,
    Id,
    CertificatePem,
    KeyPem,
    Algorithm,
    RetiredAt,
    CreatedAt,
    UpdatedAt,
}

#[derive(Iden)]
enum CertificateAuthorityPqc {
    Table,
}
