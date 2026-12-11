pub mod core;
pub mod domain;

use std::{env::var as get_var, str::FromStr};

use argus::errors::error::ArgusErr;
use sqlx::{
    SqlitePool,
    postgres::{PgConnectOptions, PgPool, PgPoolOptions},
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

pub use sqlx::migrate::MigrateError;

use crate::{core::database::Pool, core::enums::Backend, domain::entities::users::Users};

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
            Pool::Postgres(pg) => sqlx::migrate!("./migrations").run(pg).await,
            Pool::SQLite(sqlite) => sqlx::migrate!("./migrations").run(sqlite).await,
        }
        .map_err(|e| ArgusErr::operation("Failed to migrate the database.", e))
    }

    pub async fn users(&self) -> Users<'_> {
        Users { pool: &self.pool }
    }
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
        .database(&database);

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
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| ArgusErr::operation("Failed to migrate the data!", e))
}

impl<'a> Users<'a> {}

impl FromStr for Backend {
    type Err = ArgusErr;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "Postgres" => Ok(Backend::Postgres),
            _ => Err(ArgusErr::operation_ori(
                "This backend is not supported yet!",
            )),
        }
    }
}
