use argus::errors::error::ArgusErr;

pub(crate) fn map_db_error(e: sqlx::Error) -> ArgusErr {
    match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            ArgusErr::operation("Data sudah ada", e)
        }
        sqlx::Error::RowNotFound => ArgusErr::NOTFOUND,
        sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed | sqlx::Error::Io(_) => {
            ArgusErr::operation("Database tidak tersedia", e)
        }
        _ => ArgusErr::operation("Database operation gagal.", e),
    }
}
