use argus::errors::error::ArgusErr;
use sea_query::{PostgresQueryBuilder, SqliteQueryBuilder};
use sea_query_sqlx::SqlxBinder;
use sqlx::{AssertSqlSafe, FromRow, PgPool, SqlitePool, postgres::PgRow, sqlite::SqliteRow};

use crate::core::helper::map_db_error;

pub(crate) enum Pool {
    Postgres(PgPool),
    SQLite(SqlitePool),
}

pub(crate) enum Tx<'a> {
    Postgres(sqlx::Transaction<'a, sqlx::Postgres>),
    SQLite(sqlx::Transaction<'a, sqlx::Sqlite>),
}

impl Pool {
    pub(crate) async fn fetch_optional<S: SqlxBinder, T>(
        &self,
        query: &S,
    ) -> Result<Option<T>, ArgusErr>
    where
        T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
    {
        match self {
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

    pub(crate) async fn fetch_one<S, T>(&self, query: &S) -> Result<T, ArgusErr>
    where
        S: SqlxBinder,
        T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
    {
        match self {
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

    pub(crate) async fn fetch_all<S, T>(&self, query: &S) -> Result<Vec<T>, ArgusErr>
    where
        S: SqlxBinder,
        T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
    {
        match self {
            Pool::Postgres(p) => {
                let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
                sqlx::query_as_with::<_, T, _>(sqlx::AssertSqlSafe(sql), args)
                    .fetch_all(p)
                    .await
            }
            Pool::SQLite(s) => {
                let (sql, args) = query.build_sqlx(SqliteQueryBuilder);
                sqlx::query_as_with::<_, T, _>(sqlx::AssertSqlSafe(sql), args)
                    .fetch_all(s)
                    .await
            }
        }
        .map_err(map_db_error)
    }

    pub(crate) async fn execute<S, T>(&self, query: &S) -> Result<u64, ArgusErr>
    where
        S: SqlxBinder,
    {
        match self {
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

    pub(crate) async fn begin(&self) -> Result<Tx<'static>, ArgusErr> {
        Ok(match self {
            Pool::Postgres(p) => Tx::Postgres(p.begin().await.map_err(map_db_error)?),
            Pool::SQLite(s) => Tx::SQLite(s.begin().await.map_err(map_db_error)?),
        })
    }
}

impl Tx<'_> {
    pub(crate) async fn fetch_optional<S: SqlxBinder, T>(
        &mut self,
        query: &S,
    ) -> Result<Option<T>, ArgusErr>
    where
        T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
    {
        match self {
            Tx::Postgres(tx) => {
                let (sql, arguments) = query.build_sqlx(PostgresQueryBuilder);
                sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                    .fetch_optional(&mut **tx)
                    .await
            }
            Tx::SQLite(tx) => {
                let (sql, arguments) = query.build_sqlx(SqliteQueryBuilder);
                sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                    .fetch_optional(&mut **tx)
                    .await
            }
        }
        .map_err(map_db_error)
    }

    pub(crate) async fn fetch_one<S, T>(&mut self, query: &S) -> Result<T, ArgusErr>
    where
        S: SqlxBinder,
        T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
    {
        match self {
            Tx::Postgres(tx) => {
                let (sql, arguments) = query.build_sqlx(PostgresQueryBuilder);
                sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                    .fetch_one(&mut **tx)
                    .await
            }
            Tx::SQLite(tx) => {
                let (sql, arguments) = query.build_sqlx(SqliteQueryBuilder);
                sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                    .fetch_one(&mut **tx)
                    .await
            }
        }
        .map_err(map_db_error)
    }

    pub(crate) async fn fetch_all<S, T>(&mut self, query: &S) -> Result<Vec<T>, ArgusErr>
    where
        S: SqlxBinder,
        T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
    {
        match self {
            Tx::Postgres(tx) => {
                let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
                sqlx::query_as_with::<_, T, _>(sqlx::AssertSqlSafe(sql), args)
                    .fetch_all(&mut **tx)
                    .await
            }
            Tx::SQLite(tx) => {
                let (sql, args) = query.build_sqlx(SqliteQueryBuilder);
                sqlx::query_as_with::<_, T, _>(sqlx::AssertSqlSafe(sql), args)
                    .fetch_all(&mut **tx)
                    .await
            }
        }
        .map_err(map_db_error)
    }

    pub(crate) async fn execute<S: SqlxBinder>(&mut self, query: &S) -> Result<u64, ArgusErr> {
        match self {
            Tx::Postgres(tx) => {
                let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
                sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
                    .execute(&mut **tx)
                    .await
                    .map(|r| r.rows_affected())
            }
            Tx::SQLite(tx) => {
                let (sql, args) = query.build_sqlx(SqliteQueryBuilder);
                sqlx::query_with(sqlx::AssertSqlSafe(sql), args)
                    .execute(&mut **tx)
                    .await
                    .map(|r| r.rows_affected())
            }
        }
        .map_err(map_db_error)
    }

    pub(crate) async fn commit(self) -> Result<(), ArgusErr> {
        match self {
            Tx::Postgres(tx) => tx.commit().await,
            Tx::SQLite(tx) => tx.commit().await,
        }
        .map_err(map_db_error)
    }
}
