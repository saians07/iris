//! Kontrak storage milik Argus (`argus::auth::testing`), dijalankan di Postgres dan SQLite.
//! Aturan yang berlaku untuk semua storage diuji di sana; tes lain di Iris hanya untuk perilaku
//! khusus Iris (audit, soft delete, purge, kode error).

use std::sync::Arc;

use argus::auth::{UserRepository, testing};
use sqlx::{
    SqlitePool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use crate::{
    auth::{IrisMfaStore, IrisRateLimiter, IrisTokenStore, IrisUserRepository},
    core::database::Pool,
    domain::entities::users::Users,
};

fn users(pool: &Pool) -> Arc<IrisUserRepository> {
    Arc::new(IrisUserRepository { pool: pool.clone() })
}

fn tokens(pool: &Pool) -> Arc<IrisTokenStore> {
    Arc::new(IrisTokenStore { pool: pool.clone() })
}

fn mfa(pool: &Pool) -> Arc<IrisMfaStore> {
    Arc::new(IrisMfaStore { pool: pool.clone() })
}

async fn user_repository(pool: Pool) {
    testing::user_repository(users(&pool), tokens(&pool)).await;
}

async fn token_store(pool: Pool) {
    testing::token_store(users(&pool), tokens(&pool)).await;
}

async fn mfa_store(pool: Pool) {
    testing::mfa_store(users(&pool), mfa(&pool)).await;
    testing::offboard_removes_mfa(users(&pool), mfa(&pool)).await;
}

async fn rate_limiter(pool: Pool) {
    testing::rate_limiter(Arc::new(IrisRateLimiter { pool })).await;
}

/// Khusus Iris: kode error dan `mark_email_verified` (jalur admin/migrasi data).
async fn iris_specific(pool: Pool) {
    let (repo, raw) = (users(&pool), Users { pool: &pool });
    let u = repo.create("a@corp.id", "A", "h").await.unwrap();
    raw.mark_email_verified(u.id).await.unwrap();
    raw.mark_email_verified(u.id).await.unwrap();
    assert!(repo.find_by_id(u.id).await.unwrap().unwrap().email_verified);
    assert_eq!(raw.mark_email_verified(9_999_999).await.unwrap_err().error_code(), 404);
    assert_eq!(repo.claim_unverified_with_identity(u.id, "iss", "sub").await.unwrap_err().error_code(), 403);
}

macro_rules! on_both {
    ($($check:ident),*) => {$(
        mod $check {
            use super::*;

            #[sqlx::test(migrations = "./migrations_postgres")]
            async fn postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
                let pg = opts.connect_with(conn.options([("search_path", "application, public")])).await.unwrap();
                super::$check(Pool::Postgres(pg)).await;
            }

            #[sqlx::test(migrations = false)]
            async fn sqlite(pool: SqlitePool) {
                crate::sqlite_migrator().run(&pool).await.unwrap();
                super::$check(Pool::SQLite(pool)).await;
            }
        }
    )*};
}

on_both!(user_repository, token_store, mfa_store, rate_limiter, iris_specific);
