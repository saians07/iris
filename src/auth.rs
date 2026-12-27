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

impl IrisUserRepository {
    /// Hapus akun lama yang emailnya tidak pernah diverifikasi. Panggil berkala (cron), hanya di aplikasi
    /// yang memakai `require_verified_email`. Lihat `Users::purge_unverified`.
    pub async fn purge_unverified(&self, older_than: std::time::Duration) -> Result<u64, ArgusErr> {
        Users { pool: &self.pool }.purge_unverified(older_than).await
    }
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

    async fn reset_password(
        &self,
        user_id: i64,
        expected_email: &str,
        expected_hash: &str,
        new_hash: &str,
    ) -> Result<bool, ArgusErr> {
        Users { pool: &self.pool }.reset_password(user_id, expected_email, expected_hash, new_hash).await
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
        expected_email: &str,
        issuer: &str,
        subject: &str,
    ) -> Result<(), ArgusErr> {
        UserIdentities { pool: &self.pool }.link(user_id, expected_email, issuer, subject).await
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

    async fn is_family_active(&self, family_id: &str, user_id: i64) -> Result<bool, ArgusErr> {
        RefreshTokens { pool: &self.pool }.is_family_active(family_id, user_id).await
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
