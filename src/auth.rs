use argus::{
    auth::{AuthUser, StoredToken, TokenStore, UserRepository},
    errors::error::ArgusErr,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::{
    core::database::Pool,
    domain::{
        dtos::users::CreateUser,
        entities::{
            refresh_tokens::{RefreshToken, RefreshTokens},
            user_identities::UserIdentities,
            users::{User, Users},
        },
    },
};

fn to_auth_user(u: User) -> AuthUser {
    AuthUser {
        id: u.id,
        email: u.email,
        fullname: u.fullname,
        is_active: u.is_active,
        password_hash: u.password_hash,
        email_verified: u.email_verified_at.is_some(),
    }
}

fn to_stored(t: RefreshToken) -> StoredToken {
    StoredToken {
        user_id: t.user_id,
        family_id: t.family_id,
        token: t.token,
        expires_at: t.expires_at,
        revoked: t.revoked_at.is_some(),
    }
}

/// Implementasi `UserRepository` menggunakan Iris + PostgreSQL.
pub struct IrisUserRepository {
    pub(crate) pool: Pool,
}

#[async_trait]
impl UserRepository for IrisUserRepository {
    async fn find_by_id(&self, id: i64) -> Result<Option<AuthUser>, ArgusErr> {
        Ok(Users { pool: &self.pool }.find_by_id(id).await?.map(to_auth_user))
    }

    async fn find_by_email(&self, email: &str) -> Result<Option<AuthUser>, ArgusErr> {
        Ok(Users { pool: &self.pool }.find_by_email(email).await?.map(to_auth_user))
    }

    /// `actor` adalah `None` karena user mendaftarkan dirinya sendiri.
    /// `email_verified_at` dibiarkan NULL: kepemilikan email belum terbukti.
    async fn create(
        &self,
        email: &str,
        fullname: &str,
        password_hash: &str,
    ) -> Result<AuthUser, ArgusErr> {
        let u = Users { pool: &self.pool }
            .create(
                CreateUser {
                    email: email.to_owned(),
                    fullname: fullname.to_owned(),
                    password_hash: password_hash.to_owned(),
                },
                None,
            )
            .await?;
        Ok(to_auth_user(u))
    }

    async fn find_by_identity(
        &self,
        issuer: &str,
        subject: &str,
    ) -> Result<Option<AuthUser>, ArgusErr> {
        Ok(UserIdentities { pool: &self.pool }
            .find_user(issuer, subject)
            .await?
            .map(to_auth_user))
    }

    async fn create_with_identity(
        &self,
        email: &str,
        fullname: &str,
        issuer: &str,
        subject: &str,
    ) -> Result<AuthUser, ArgusErr> {
        let u = UserIdentities { pool: &self.pool }
            .create_user_with_identity(email, fullname, issuer, subject)
            .await?;
        Ok(to_auth_user(u))
    }

    async fn link_identity(
        &self,
        user_id: i64,
        issuer: &str,
        subject: &str,
    ) -> Result<(), ArgusErr> {
        UserIdentities { pool: &self.pool }.link(user_id, issuer, subject).await
    }
}

/// Implementasi `TokenStore` menggunakan Iris + PostgreSQL.
pub struct IrisTokenStore {
    pub(crate) pool: Pool,
}

#[async_trait]
impl TokenStore for IrisTokenStore {
    async fn store(
        &self,
        user_id: i64,
        family_id: &str,
        token: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), ArgusErr> {
        RefreshTokens { pool: &self.pool }
            .create(user_id, family_id, token, expires_at)
            .await
    }

    async fn find(&self, token: &str) -> Result<Option<StoredToken>, ArgusErr> {
        Ok(RefreshTokens { pool: &self.pool }.find(token).await?.map(to_stored))
    }

    async fn consume(&self, token: &str) -> Result<Option<StoredToken>, ArgusErr> {
        Ok(RefreshTokens { pool: &self.pool }.consume(token).await?.map(to_stored))
    }

    async fn revoke_family(&self, family_id: &str) -> Result<(), ArgusErr> {
        RefreshTokens { pool: &self.pool }.revoke_family(family_id).await
    }

    async fn revoke_all_for_user(&self, user_id: i64) -> Result<(), ArgusErr> {
        RefreshTokens { pool: &self.pool }.revoke_all_for_user(user_id).await
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use sqlx::{
        SqlitePool,
        postgres::{PgConnectOptions, PgPoolOptions},
    };

    use super::*;

    /// Skenario yang sama dijalankan di kedua backend agar perilakunya terjamin identik.
    async fn exercise(pool: Pool) {
        let users = IrisUserRepository { pool: pool.clone() };
        let tokens = IrisTokenStore { pool: pool.clone() };

        // registrasi password: belum terverifikasi; lookup email case-insensitive
        let u = users.create("alice@corp.id", "Alice", "hash").await.unwrap();
        assert!(!u.email_verified);
        assert_eq!(users.find_by_email("ALICE@Corp.ID").await.unwrap().unwrap().id, u.id);
        assert!(users.create("Alice@corp.id", "Dup", "hash").await.is_err());

        // SSO: user baru terverifikasi + identitas dalam satu transaksi
        let s = users.create_with_identity("bob@corp.id", "Bob", "iss", "sub-bob").await.unwrap();
        assert!(s.email_verified && s.password_hash.is_empty());
        assert_eq!(users.find_by_identity("iss", "sub-bob").await.unwrap().unwrap().id, s.id);
        assert!(users.find_by_identity("iss", "nope").await.unwrap().is_none());
        // gagal di tengah transaksi -> user tidak tertinggal
        assert!(users.create_with_identity("eve@corp.id", "Eve", "iss", "sub-bob").await.is_err());
        assert!(users.find_by_email("eve@corp.id").await.unwrap().is_none());

        // penautan: UNIQUE(issuer, subject) dan UNIQUE(user_id, issuer)
        users.link_identity(u.id, "iss", "sub-alice").await.unwrap();
        assert!(users.link_identity(s.id, "iss", "sub-alice").await.is_err());
        assert!(users.link_identity(u.id, "iss", "sub-alice-2").await.is_err());

        // token: consume atomik (tepat satu pemenang), reuse terdeteksi lewat find
        let exp = Utc::now() + Duration::hours(1);
        tokens.store(u.id, "fam", "h1", exp).await.unwrap();
        tokens.store(u.id, "fam", "h2", exp).await.unwrap();
        tokens.store(u.id, "other", "h3", exp).await.unwrap();

        let mut tasks = Vec::new();
        for _ in 0..8 {
            let t = IrisTokenStore { pool: pool.clone() };
            tasks.push(tokio::spawn(async move { t.consume("h1").await.unwrap().is_some() }));
        }
        let mut winners = 0;
        for t in tasks {
            winners += t.await.unwrap() as u32;
        }
        assert_eq!(winners, 1);
        assert!(tokens.find("h1").await.unwrap().unwrap().revoked);

        tokens.revoke_family("fam").await.unwrap();
        assert!(tokens.find("h2").await.unwrap().unwrap().revoked);
        assert!(!tokens.find("h3").await.unwrap().unwrap().revoked);

        tokens.revoke_all_for_user(u.id).await.unwrap();
        assert!(tokens.find("h3").await.unwrap().unwrap().revoked);
        assert!(tokens.find("missing").await.unwrap().is_none());
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn auth_flow_postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = opts
            .connect_with(conn.options([("search_path", "application, public")]))
            .await
            .unwrap();
        exercise(Pool::Postgres(pg)).await;
    }

    #[sqlx::test(migrations = false)]
    async fn auth_flow_sqlite(pool: SqlitePool) {
        crate::sqlite_migrator().run(&pool).await.unwrap();
        exercise(Pool::SQLite(pool)).await;
    }
}
