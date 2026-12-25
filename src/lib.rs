pub mod auth;
#[cfg(test)]
mod auth_race_tests;
pub mod core;
pub mod domain;

use std::env::var as get_var;

use argus::errors::error::ArgusErr;
use sqlx::{
    SqlitePool,
    postgres::{PgConnectOptions, PgPool, PgPoolOptions},
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

pub use sqlx::migrate::MigrateError;

use crate::{
    auth::{IrisTokenStore, IrisUserRepository},
    core::database::Pool,
    core::enums::Backend,
    domain::entities::users::Users,
};

pub struct Iris {
    pool: Pool,
}

impl Iris {
    pub async fn connect(backend: Backend) -> Result<Self, ArgusErr> {
        dotenvy::dotenv().ok();
        let pool = match backend {
            Backend::Postgres => Pool::Postgres(connect_postgres().await?),
            Backend::SQLite => Pool::SQLite(connect_sqlite().await?),
        };

        Ok(Self { pool })
    }

    pub async fn run_migrations(&self) -> Result<(), ArgusErr> {
        match &self.pool {
            Pool::Postgres(pg) => sqlx::migrate!("./migrations_postgres").run(pg).await,
            Pool::SQLite(sqlite) => sqlite_migrator().run(sqlite).await,
        }
        .map_err(|e| ArgusErr::operation("Failed to migrate the database.", e))
    }

    pub async fn users(&self) -> Users<'_> {
        Users { pool: &self.pool }
    }

    /// Kembalikan `IrisUserRepository` untuk dinjeksikan ke `ArgusAuth`.
    pub fn user_repository(&self) -> IrisUserRepository {
        IrisUserRepository { pool: self.pool.clone() }
    }

    /// Kembalikan `IrisTokenStore` untuk dinjeksikan ke `ArgusAuth`.
    pub fn token_store(&self) -> IrisTokenStore {
        IrisTokenStore { pool: self.pool.clone() }
    }
}

/// `sqlx.toml` (table-name/create-schemas bernama schema `application`) hanya valid untuk
/// Postgres; SQLite tidak punya schema, jadi nilai itu di-override di sini.
pub(crate) fn sqlite_migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations_sqlite");
    migrator.table_name = std::borrow::Cow::Borrowed("_iris_migration");
    migrator.create_schemas = std::borrow::Cow::Borrowed(&[]);
    migrator
}

macro_rules! env {
    ($key:expr) => {
        get_var($key).map_err(|e| ArgusErr::operation("Failed to fetch connection data!", e))
    };
}

async fn connect_postgres() -> Result<PgPool, ArgusErr> {
    let username = env!("database_username")?;
    let password = env!("database_password")?;
    let database = env!("database_name")?;
    let host = env!("database_host")?;
    let port = env!("database_port")?;

    let opts = PgConnectOptions::new()
        .host(&host)
        .port(
            port.parse()
                .map_err(|e| ArgusErr::operation("Database port harus angka.", e))?,
        )
        .username(&username)
        .password(&password)
        .database(&database)
        .options([("search_path", "application, public")]);

    PgPoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await
        .map_err(|e| ArgusErr::operation("Failed to connect to db!", e))
}

async fn connect_sqlite() -> Result<SqlitePool, ArgusErr> {
    let path = env!("sqlite_path")?;

    let opts = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);

    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .map_err(|e| ArgusErr::operation("Failed to connect to db!", e))
}

pub async fn run_migrations_postgres(pool: &PgPool) -> Result<(), ArgusErr> {
    sqlx::migrate!("./migrations_postgres")
        .run(pool)
        .await
        .map_err(|e| ArgusErr::operation("Failed to migrate the data!", e))
}

pub async fn run_migrations_sqlite(pool: &SqlitePool) -> Result<(), ArgusErr> {
    sqlite_migrator()
        .run(pool)
        .await
        .map_err(|e| ArgusErr::operation("Failed to migrate the data!", e))
}

impl<'a> Users<'a> {}
