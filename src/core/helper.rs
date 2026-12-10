use argus::errors::error::ArgusErr;
use sea_query::{PostgresQueryBuilder, SelectStatement, SqliteQueryBuilder};
use sea_query_sqlx::{SqlxBinder, SqlxValues};
use sqlx::{AssertSqlSafe, FromRow, postgres::PgRow, sqlite::SqliteRow};

use crate::core::enums::Pool;

pub(crate) async fn fetch_optional<S: SqlxBinder, T>(
    query: &S,
    pool: &Pool,
) -> Result<Option<T>, ArgusErr>
where
    T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
{
    match pool {
        Pool::Postgres(p) => {
            let (sql, arguments) = query.build_sqlx(PostgresQueryBuilder);
            sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                .fetch_optional(p)
                .await
        }
        Pool::SQLite(s) => {
            let (sql, arguments) = query.build_sqlx(SqliteQueryBuilder);
            sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                .fetch_optional(s)
                .await
        }
    }
    .map_err(map_db_error)
}

pub(crate) async fn fetch_one<S, T>(query: &S, pool: &Pool) -> Result<T, ArgusErr>
where
    S: SqlxBinder,
    T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
{
    match pool {
        Pool::Postgres(p) => {
            let (sql, arguments) = query.build_sqlx(PostgresQueryBuilder);
            sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                .fetch_one(p)
                .await
        }
        Pool::SQLite(s) => {
            let (sql, arguments) = query.build_sqlx(SqliteQueryBuilder);
            sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                .fetch_one(s)
                .await
        }
    }
    .map_err(map_db_error)
}

pub(crate) async fn execute<S, T>(query: &S, pool: &Pool) -> Result<u64, ArgusErr>
where
    S: SqlxBinder,
{
    match pool {
        Pool::Postgres(p) => {
            let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
            sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
                .execute(p)
                .await
                .map(|r| r.rows_affected())
        }
        Pool::SQLite(s) => {
            let (sql, args) = query.build_sqlx(SqliteQueryBuilder);
            sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
                .execute(s)
                .await
                .map(|r| r.rows_affected())
        }
    }
    .map_err(map_db_error)
}

fn map_db_error(e: sqlx::Error) -> ArgusErr {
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
