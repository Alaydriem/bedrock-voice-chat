use sea_orm::DbErr;

use crate::runtime::ca_cert::CaCertificateError;

/// A certificate authority that the database cannot read, write or supply.
#[derive(Debug, thiserror::Error)]
pub enum CaStoreError {
    #[error(transparent)]
    Database(#[from] DbErr),
    #[error(transparent)]
    Certificate(#[from] CaCertificateError),
    #[error("importing the legacy certificate authority: {0}")]
    ImportLegacy(DbErr),
    #[error("updating the legacy certificate authority: {0}")]
    UpdateLegacy(DbErr),
    #[error("storing the root certificate authority: {0}")]
    StoreRoot(DbErr),
    #[error("the stored root certificate authority has no key")]
    RootHasNoKey,
    #[error("updating the root certificate authority: {0}")]
    UpdateRoot(DbErr),
    #[error("retiring the legacy certificate authority: {0}")]
    RetireLegacy(DbErr),
    #[error("the database holds no certificate authority")]
    NoAuthority,
}
