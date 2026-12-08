use sqlx::{PgPool, SqlitePool};

#[derive(Debug, Clone)]
pub enum Backend {
    Postgres,
    SQLite,
}

pub(crate) enum Pool {
    Postgres(PgPool),
    SQLite(SqlitePool),
}
