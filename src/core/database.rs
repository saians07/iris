use argus::errors::error::ArgusErr;
use sea_query::{PostgresQueryBuilder, SqliteQueryBuilder};
use sea_query_sqlx::SqlxBinder;
use sqlx::{AssertSqlSafe, FromRow, PgPool, SqlitePool, postgres::PgRow, sqlite::SqliteRow};

use crate::core::{helper::map_db_error, time::sqlite_values};

#[derive(Clone)]
pub(crate) enum Pool {
    Postgres(PgPool),
    SQLite(SqlitePool),
}

pub(crate) enum Tx {
    Postgres(sqlx::Transaction<'static, sqlx::Postgres>),
    SQLite(sqlx::Transaction<'static, sqlx::Sqlite>),
}

macro_rules! impl_sql_func {
    ($E: ident, [$($m:tt)?], |$x:ident| $ex:expr) => {
        #[allow(dead_code)] // tidak semua metode dipakai oleh Pool dan Tx, terutama tanpa fitur `auth`
        impl $E {
            pub(crate) async fn fetch_optional<S: SqlxBinder, T>(
                & $($m)? self,
                query: &S,
            ) -> Result<Option<T>, ArgusErr>
            where
                T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
            {
                match self {
                    $E::Postgres($x) => {
                        let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
                        sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), args)
                            .fetch_optional($ex)
                            .await
                    }
                    $E::SQLite($x) => {
                        let (sql, arguments) = query.build_sqlx(SqliteQueryBuilder);
                        let arguments = sqlite_values(arguments);
                        sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                            .fetch_optional($ex)
                            .await
                    }
                }
                .map_err(map_db_error)
            }

            pub(crate) async fn fetch_one<S, T>(
                & $($m)? self,
                query: &S,
            ) -> Result<T, ArgusErr>
            where
                S: SqlxBinder,
                T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
            {
                match self {
                    $E::Postgres($x) => {
                        let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
                        sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), args)
                            .fetch_one($ex)
                            .await
                    }
                    $E::SQLite($x) => {
                        let (sql, arguments) = query.build_sqlx(SqliteQueryBuilder);
                        let arguments = sqlite_values(arguments);
                        sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), arguments)
                            .fetch_one($ex)
                            .await
                    }
                }
                .map_err(map_db_error)
            }

            pub(crate) async fn fetch_all<S, T>(& $($m)? self, query: &S) -> Result<Vec<T>, ArgusErr>
            where
                S: SqlxBinder,
                T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin,
            {
                match self {
                    $E::Postgres($x) => {
                        let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
                        sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), args).fetch_all($ex).await
                    }
                    $E::SQLite($x) => {
                        let (sql, args) = query.build_sqlx(SqliteQueryBuilder);
                        let args = sqlite_values(args);
                        sqlx::query_as_with::<_, T, _>(AssertSqlSafe(sql), args).fetch_all($ex).await
                    }
                }
                .map_err(map_db_error)
            }

            pub(crate) async fn execute<S: SqlxBinder>(& $($m)? self, query: &S) -> Result<u64, ArgusErr> {
                match self {
                    $E::Postgres($x) => {
                        let (sql, args) = query.build_sqlx(PostgresQueryBuilder);
                        sqlx::query_with(AssertSqlSafe(sql), args).execute($ex).await.map(|r| r.rows_affected())
                    }
                    $E::SQLite($x) => {
                        let (sql, args) = query.build_sqlx(SqliteQueryBuilder);
                        let args = sqlite_values(args);
                        sqlx::query_with(AssertSqlSafe(sql), args).execute($ex).await.map(|r| r.rows_affected())
                    }
                }
                .map_err(map_db_error)
            }
        }
    };
}

impl_sql_func!(Pool, [], |p| p);
impl_sql_func!(Tx, [mut], |t| &mut **t);

impl Pool {
    pub(crate) async fn begin(&self) -> Result<Tx, ArgusErr> {
        Ok(match self {
            Pool::Postgres(p) => Tx::Postgres(p.begin().await.map_err(map_db_error)?),
            Pool::SQLite(s) => Tx::SQLite(s.begin().await.map_err(map_db_error)?),
        })
    }
}

impl Tx {
    pub(crate) async fn commit(self) -> Result<(), ArgusErr> {
        match self {
            Tx::Postgres(tx) => tx.commit().await,
            Tx::SQLite(tx) => tx.commit().await,
        }
        .map_err(map_db_error)
    }

    pub(crate) async fn rollback(self) -> Result<(), ArgusErr> {
        match self {
            Tx::Postgres(tx) => tx.rollback().await,
            Tx::SQLite(tx) => tx.rollback().await,
        }
        .map_err(map_db_error)
    }
}
