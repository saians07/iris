use argus::{
    auth::{AuthUser, MfaRecord, MfaStore, RateLimiter, StoredToken, TokenStore, UserRepository},
    errors::error::ArgusErr,
};
use async_trait::async_trait;
use jiff::Timestamp;

use crate::{
    core::database::Pool,
    domain::{
        dtos::users::CreateUser,
        entities::{
            auth_rate_limits::AuthRateLimits,
            refresh_tokens::{RefreshToken, RefreshTokens},
            user_identities::UserIdentities,
            user_mfa_factors::UserMfaFactors,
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

fn to_stored(t: RefreshToken, family_expires_at: Timestamp, family_revoked: bool) -> StoredToken {
    StoredToken {
        user_id: t.user_id,
        family_id: t.family_id,
        family_expires_at,
        token: t.token,
        expires_at: t.expires_at.to_jiff(),
        revoked: t.revoked_at.is_some() || family_revoked,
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

    async fn verify_email_with_password(&self, user_id: i64, password_hash: &str) -> Result<bool, ArgusErr> {
        Users { pool: &self.pool }.verify_email_with_password(user_id, password_hash).await
    }

    async fn reset_password(&self, user_id: i64, expected_hash: &str, new_hash: &str) -> Result<bool, ArgusErr> {
        Users { pool: &self.pool }.reset_password(user_id, expected_hash, new_hash).await
    }

    async fn replace_password_hash(&self, user_id: i64, expected_hash: &str, new_hash: &str) -> Result<bool, ArgusErr> {
        Users { pool: &self.pool }.replace_password_hash(user_id, expected_hash, new_hash).await
    }

    async fn change_password(&self, user_id: i64, expected_hash: &str, new_hash: &str) -> Result<bool, ArgusErr> {
        Users { pool: &self.pool }.change_password(user_id, expected_hash, new_hash).await
    }

    async fn change_email(
        &self,
        user_id: i64,
        expected_email: &str,
        expected_hash: &str,
        new_email: &str,
    ) -> Result<bool, ArgusErr> {
        Users { pool: &self.pool }.change_email(user_id, expected_email, expected_hash, new_email).await
    }

    async fn offboard(&self, user_id: i64) -> Result<bool, ArgusErr> {
        Users { pool: &self.pool }.offboard(user_id, None).await
    }

    async fn claim_unverified_with_identity(
        &self,
        user_id: i64,
        issuer: &str,
        subject: &str,
    ) -> Result<(), ArgusErr> {
        UserIdentities { pool: &self.pool }
            .claim_unverified(user_id, issuer, subject)
            .await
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

impl IrisTokenStore {
    /// Bersihkan family/token yang umur absolutnya sudah lewat. Panggil berkala (cron).
    pub async fn purge_expired(&self) -> Result<u64, ArgusErr> {
        RefreshTokens { pool: &self.pool }.purge_expired().await
    }

    async fn with_family(&self, t: RefreshToken) -> Result<StoredToken, ArgusErr> {
        let family = RefreshTokens { pool: &self.pool }
            .family(&t.family_id)
            .await?
            .ok_or_else(|| ArgusErr::operation_ori("Refresh token without family"))?;
        Ok(to_stored(t, family.expires_at.to_jiff(), family.revoked_at.is_some()))
    }
}

#[async_trait]
impl TokenStore for IrisTokenStore {
    async fn store(
        &self,
        user_id: i64,
        family_id: &str,
        family_expires_at: Timestamp,
        token: &str,
        expires_at: Timestamp,
    ) -> Result<(), ArgusErr> {
        RefreshTokens { pool: &self.pool }
            .create(user_id, family_id, family_expires_at, token, expires_at)
            .await
    }

    async fn find(&self, token: &str) -> Result<Option<StoredToken>, ArgusErr> {
        match (RefreshTokens { pool: &self.pool }).find(token).await? {
            Some(t) => Ok(Some(self.with_family(t).await?)),
            None => Ok(None),
        }
    }

    async fn consume(&self, token: &str) -> Result<Option<StoredToken>, ArgusErr> {
        match (RefreshTokens { pool: &self.pool }).consume(token).await? {
            Some(t) => Ok(Some(self.with_family(t).await?)),
            None => Ok(None),
        }
    }

    async fn revoke_family(&self, family_id: &str) -> Result<(), ArgusErr> {
        RefreshTokens { pool: &self.pool }.revoke_family(family_id).await
    }

    async fn revoke_all_for_user(&self, user_id: i64) -> Result<(), ArgusErr> {
        RefreshTokens { pool: &self.pool }.revoke_all_for_user(user_id).await
    }

    async fn is_family_revoked(&self, family_id: &str) -> Result<bool, ArgusErr> {
        RefreshTokens { pool: &self.pool }.is_family_revoked(family_id).await
    }

    async fn is_family_active(&self, family_id: &str) -> Result<bool, ArgusErr> {
        RefreshTokens { pool: &self.pool }.is_family_active(family_id).await
    }
}

/// `MfaStore` lewat database, untuk `MfaConfig::new(Arc::new(iris.mfa_store()), ..)`.
pub struct IrisMfaStore {
    pub(crate) pool: Pool,
}

#[async_trait]
impl MfaStore for IrisMfaStore {
    async fn list(&self, user_id: i64) -> Result<Vec<MfaRecord>, ArgusErr> {
        UserMfaFactors { pool: &self.pool }.list(user_id).await
    }

    async fn insert(&self, record: MfaRecord) -> Result<(), ArgusErr> {
        UserMfaFactors { pool: &self.pool }.insert(record).await
    }

    async fn replace_data(&self, id: &str, expected: &str, new: &str) -> Result<bool, ArgusErr> {
        UserMfaFactors { pool: &self.pool }.replace_data(id, expected, new).await
    }

    async fn remove(&self, user_id: i64, id: &str) -> Result<bool, ArgusErr> {
        UserMfaFactors { pool: &self.pool }.remove(user_id, id).await
    }

    async fn remove_all(&self, user_id: i64) -> Result<(), ArgusErr> {
        UserMfaFactors { pool: &self.pool }.remove_all(user_id).await
    }
}

/// `RateLimiter` lewat database: hitungannya dibagi antar instance dan bertahan saat restart.
pub struct IrisRateLimiter {
    pub(crate) pool: Pool,
}

impl IrisRateLimiter {
    /// Bersihkan hitungan yang jendelanya sudah lewat. Panggil berkala (cron).
    pub async fn purge_expired(&self) -> Result<u64, ArgusErr> {
        AuthRateLimits { pool: &self.pool }.purge_expired().await
    }
}

#[async_trait]
impl RateLimiter for IrisRateLimiter {
    async fn hit(&self, key: &str, window: std::time::Duration) -> Result<u32, ArgusErr> {
        let hits = AuthRateLimits { pool: &self.pool }.hit(key, window).await?;
        Ok(u32::try_from(hits).unwrap_or(u32::MAX))
    }

    async fn count(&self, key: &str) -> Result<u32, ArgusErr> {
        let hits = AuthRateLimits { pool: &self.pool }.count(key).await?;
        Ok(u32::try_from(hits).unwrap_or(u32::MAX))
    }

    async fn clear(&self, key: &str) -> Result<(), ArgusErr> {
        AuthRateLimits { pool: &self.pool }.clear(key).await
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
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

        // token: umur absolut family ikut tersimpan dan terbaca lewat find()
        let exp = Timestamp::now() + SignedDuration::from_hours(1);
        let fam_exp = Timestamp::now() + SignedDuration::from_hours(30 * 24);
        tokens.store(u.id, "fam", fam_exp, "h1", exp).await.unwrap();
        tokens.store(u.id, "fam", fam_exp, "h2", exp).await.unwrap();
        tokens.store(u.id, "other", fam_exp, "h3", exp).await.unwrap();
        tokens.store(s.id, "bobs", fam_exp, "h4", exp).await.unwrap();
        let f = tokens.find("h1").await.unwrap().unwrap();
        assert_eq!(f.family_id, "fam");
        assert!(f.family_expires_at.duration_since(fam_exp).abs() < SignedDuration::from_millis(1));
        assert!(!f.revoked);

        // consume atomik: 8 paralel -> tepat satu pemenang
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

        // revoke_family: tombstone persisten, token yang disimpan SESUDAHNYA tetap terdeteksi
        assert!(!tokens.is_family_revoked("fam").await.unwrap());
        assert!(!tokens.is_family_revoked("unknown").await.unwrap());
        tokens.revoke_family("fam").await.unwrap();
        assert!(tokens.is_family_revoked("fam").await.unwrap());
        assert!(tokens.find("h2").await.unwrap().unwrap().revoked);
        tokens.store(u.id, "fam", fam_exp, "h5", exp).await.unwrap();
        assert!(tokens.is_family_revoked("fam").await.unwrap());
        assert!(!tokens.is_family_revoked("other").await.unwrap());

        // revoke_all_for_user: semua family milik user, bukan milik user lain
        tokens.revoke_all_for_user(u.id).await.unwrap();
        assert!(tokens.is_family_revoked("other").await.unwrap());
        assert!(tokens.find("h3").await.unwrap().unwrap().revoked);
        assert!(!tokens.is_family_revoked("bobs").await.unwrap());
        assert!(!tokens.find("h4").await.unwrap().unwrap().revoked);
        assert!(tokens.find("missing").await.unwrap().is_none());

        // claim: akun belum terverifikasi diambil alih pemilik email (terbukti lewat IdP)
        let squat = users.create("victim@corp.id", "Squatter", "attacker-hash").await.unwrap();
        assert!(!squat.email_verified && !squat.password_hash.is_empty());
        users.claim_unverified_with_identity(squat.id, "iss", "sub-victim").await.unwrap();
        let claimed = users.find_by_identity("iss", "sub-victim").await.unwrap().unwrap();
        assert_eq!(claimed.id, squat.id);
        assert!(claimed.email_verified);
        assert!(claimed.password_hash.is_empty());

        // verifikasi email: password pendaftar tertimpa, dan hanya berlaku sekali
        let plain = users.create("plain@corp.id", "Plain", "hash").await.unwrap();
        assert!(!plain.email_verified);
        assert!(users.verify_email_with_password(plain.id, "owner-hash").await.unwrap());
        assert!(!users.verify_email_with_password(plain.id, "replayed-hash").await.unwrap());
        let verified = users.find_by_id(plain.id).await.unwrap().unwrap();
        assert!(verified.email_verified);
        assert_eq!(verified.password_hash, "owner-hash");
        assert!(!users.verify_email_with_password(9_999_999, "x").await.unwrap());

        // Users::mark_email_verified (jalur admin/migrasi data): idempoten, tidak ada = NOTFOUND
        let raw = Users { pool: &pool };
        raw.mark_email_verified(u.id).await.unwrap();
        raw.mark_email_verified(u.id).await.unwrap();
        assert_eq!(raw.mark_email_verified(9_999_999).await.unwrap_err().error_code(), 404);

        // claim pada akun yang sudah terverifikasi harus gagal tanpa mengubah apa pun
        assert_eq!(
            users.claim_unverified_with_identity(s.id, "iss", "sub-evil").await.unwrap_err().error_code(),
            403
        );
        assert!(users.find_by_identity("iss", "sub-evil").await.unwrap().is_none());
        assert!(users.find_by_id(s.id).await.unwrap().unwrap().password_hash.is_empty());
        assert_eq!(
            users.claim_unverified_with_identity(squat.id, "iss", "sub-again").await.unwrap_err().error_code(),
            403
        );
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
