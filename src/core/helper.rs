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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_not_found_maps_to_notfound() {
        let err = map_db_error(sqlx::Error::RowNotFound);
        assert!(matches!(err, ArgusErr::NOTFOUND));
    }

    #[test]
    fn pool_timed_out_maps_to_unavailable() {
        let err = map_db_error(sqlx::Error::PoolTimedOut);
        assert!(matches!(err, ArgusErr::Operation { .. }));
        assert!(err.to_string().contains("tidak tersedia"));
    }

    #[test]
    fn pool_closed_maps_to_unavailable() {
        let err = map_db_error(sqlx::Error::PoolClosed);
        assert!(matches!(err, ArgusErr::Operation { .. }));
        assert!(err.to_string().contains("tidak tersedia"));
    }

    #[test]
    fn unknown_error_maps_to_operation_failed() {
        let err = map_db_error(sqlx::Error::TypeNotFound { type_name: "unknown".to_string() });
        assert!(matches!(err, ArgusErr::Operation { .. }));
        assert!(err.to_string().contains("gagal"));
    }
}
