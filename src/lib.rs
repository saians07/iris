#[cfg(feature = "auth")]
pub mod auth;
#[cfg(all(test, feature = "auth"))]
mod auth_race_tests;
#[cfg(all(test, feature = "auth"))]
mod contract_tests;
#[cfg(all(test, feature = "auth"))]
mod hardening_tests;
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

#[cfg(feature = "auth")]
use crate::auth::{IrisMfaStore, IrisRateLimiter, IrisTokenStore, IrisUserRepository};
use crate::{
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
}

#[cfg(feature = "auth")]
impl Iris {
    /// Kembalikan `IrisUserRepository` untuk dinjeksikan ke `ArgusAuth`.
    pub fn user_repository(&self) -> IrisUserRepository {
        IrisUserRepository { pool: self.pool.clone() }
    }

    /// Kembalikan `IrisTokenStore` untuk dinjeksikan ke `ArgusAuth`.
    pub fn token_store(&self) -> IrisTokenStore {
        IrisTokenStore { pool: self.pool.clone() }
    }

    /// Kembalikan `IrisMfaStore` untuk `MfaConfig::new(Arc::new(iris.mfa_store()), ..)`.
    pub fn mfa_store(&self) -> IrisMfaStore {
        IrisMfaStore { pool: self.pool.clone() }
    }

    /// Kembalikan `IrisRateLimiter` untuk `RateLimits::new(Arc::new(iris.rate_limiter()))`.
    pub fn rate_limiter(&self) -> IrisRateLimiter {
        IrisRateLimiter { pool: self.pool.clone() }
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

/// Mode TLS Postgres dari `database_ssl_mode`. Tanpa nilai: `verify-full` untuk host jaringan,
/// `prefer` hanya untuk loopback / unix socket (pengembangan lokal).
pub(crate) fn resolve_ssl_mode(
    host: &str,
    configured: Option<&str>,
) -> Result<sqlx::postgres::PgSslMode, ArgusErr> {
    use sqlx::postgres::PgSslMode::*;
    match configured.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") => {
            let local = matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
                || host.starts_with('/');
            Ok(if local { Prefer } else { VerifyFull })
        }
        Some("disable") => Ok(Disable),
        Some("allow") => Ok(Allow),
        Some("prefer") => Ok(Prefer),
        Some("require") => Ok(Require),
        Some("verify-ca") => Ok(VerifyCa),
        Some("verify-full") => Ok(VerifyFull),
        Some(other) => Err(ArgusErr::operation_ori(format!(
            "database_ssl_mode tidak dikenal: {other}"
        ))),
    }
}

async fn connect_postgres() -> Result<PgPool, ArgusErr> {
    let username = env!("database_username")?;
    let password = env!("database_password")?;
    let database = env!("database_name")?;
    let host = env!("database_host")?;
    let port = env!("database_port")?;

    let ssl_mode = resolve_ssl_mode(&host, get_var("database_ssl_mode").ok().as_deref())?;

    let mut opts = PgConnectOptions::new()
        .ssl_mode(ssl_mode)
        .host(&host)
        .port(
            port.parse()
                .map_err(|e| ArgusErr::operation("Database port harus angka.", e))?,
        )
        .username(&username)
        .password(&password)
        .database(&database)
        .options([("search_path", "application, public")]);
    if let Ok(root) = get_var("database_ssl_root_cert") {
        opts = opts.ssl_root_cert(root);
    }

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

#[cfg(test)]
mod tls_tests {
    use super::resolve_ssl_mode;
    use sqlx::postgres::PgSslMode::*;

    #[test]
    fn default_depends_on_host() {
        assert!(matches!(resolve_ssl_mode("localhost", None).unwrap(), Prefer));
        assert!(matches!(resolve_ssl_mode("127.0.0.1", None).unwrap(), Prefer));
        assert!(matches!(resolve_ssl_mode("::1", None).unwrap(), Prefer));
        assert!(matches!(resolve_ssl_mode("/var/run/postgresql", None).unwrap(), Prefer));
        assert!(matches!(resolve_ssl_mode("db.internal", None).unwrap(), VerifyFull));
        assert!(matches!(resolve_ssl_mode("10.0.0.5", Some("")).unwrap(), VerifyFull));
    }

    #[test]
    fn explicit_modes_and_garbage() {
        assert!(matches!(resolve_ssl_mode("db", Some("require")).unwrap(), Require));
        assert!(matches!(resolve_ssl_mode("db", Some(" Verify-CA ")).unwrap(), VerifyCa));
        assert!(matches!(resolve_ssl_mode("db", Some("disable")).unwrap(), Disable));
        assert!(resolve_ssl_mode("db", Some("yes-please")).is_err());
    }
}
