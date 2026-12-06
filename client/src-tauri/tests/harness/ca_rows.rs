use std::path::Path;

use rusqlite::Connection;

/// Direct reads and writes of the server's `certificate_authority` table, for scenarios that
/// move the bridge schedule or check what the server kept.
pub struct CaRows;

impl CaRows {
    /// Moves the root's creation time `days` into the past, which is how a scenario makes the
    /// bridge schedule due without waiting for it.
    pub fn backdate_root(db: &Path, days: i64) {
        let conn = Connection::open(db).expect("open the server database");
        let seconds = days * 24 * 60 * 60;
        let changed = conn
            .execute(
                "UPDATE certificate_authority SET created_at = created_at - ?1 WHERE id = 2",
                [seconds],
            )
            .expect("backdate the root");
        assert_eq!(changed, 1, "the root row exists");
    }

    /// The legacy authority's row: when it was retired, and the private key it still holds.
    pub fn legacy(db: &Path) -> (Option<i64>, Option<String>) {
        let conn = Connection::open(db).expect("open the server database");
        conn.query_row(
            "SELECT retired_at, key_pem FROM certificate_authority WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("read the legacy row")
    }
}
