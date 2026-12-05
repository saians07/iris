pub mod users;

use std::{env::var as get_var, str::FromStr};

use argus::errors::error::ArgusErr;
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

pub use sqlx::migrate::MigrateError;

pub enum Backend {
    Postgres,
}

macro_rules! env {
    ($key:expr) => {
        get_var($key).map_err(|e| ArgusErr::operation("Failed to fetch connection data!", e))
    };
}

pub async fn connect_postgres() -> Result<PgPool, ArgusErr> {
    dotenvy::dotenv().ok();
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

pub async fn run_migrations_postgres(pool: &PgPool) -> Result<(), ArgusErr> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| ArgusErr::operation("Failed to migrate the data!", e))
}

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
