use argus::errors::error::ArgusErr;
use sea_query::{Alias, Expr, ExprTrait, Query, enum_def};

use super::users::{User, UserIden, Users, revoke_sessions};
use crate::core::{database::Pool, time::DbTime};

#[enum_def]
#[derive(Debug, sqlx::FromRow)]
pub struct UserIdentity {
    pub id: i64,
    pub user_id: i64,
    pub issuer: String,
    pub subject: String,
    pub created_at: jiff_sqlx::Timestamp,
}

pub(crate) struct UserIdentities<'a> {
    pub(crate) pool: &'a Pool,
}

impl UserIdentities<'_> {
    pub async fn find_user(&self, issuer: &str, subject: &str) -> Result<Option<User>, ArgusErr> {
        let q = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("user_identities"))
            .and_where(Expr::col(UserIdentityIden::Issuer).eq(issuer))
            .and_where(Expr::col(UserIdentityIden::Subject).eq(subject))
            .to_owned();

        let identity: Option<UserIdentity> = self.pool.fetch_optional(&q).await?;
        match identity {
            Some(i) => Users { pool: self.pool }.find_by_id(i.user_id).await,
            None => Ok(None),
        }
    }

    /// Dibatasi UNIQUE(issuer, subject) dan UNIQUE(user_id, issuer) di database.
    /// Satu transaksi: password dikosongkan (akun menjadi SSO-only, sehingga password hasil
    /// pre-hijack tidak bisa dipakai lagi), identitas ditautkan, semua sesi dicabut, audit
    /// `user.link_sso` dicatat.
    /// Gagal di tengah jalan = tidak ada perubahan sama sekali.
    pub async fn link(&self, user_id: i64, issuer: &str, subject: &str) -> Result<(), ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let wipe = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::PasswordHash, "")
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(user_id))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();
        if tx.execute(&wipe).await? != 1 {
            tx.rollback().await?;
            return Err(ArgusErr::FORBIDDEN);
        }

        tx.execute(&insert_identity(user_id, issuer, subject)).await?;
        revoke_sessions(&mut tx, user_id, now).await?;

        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([
                Expr::cust("NULL"),
                "user.link_sso".into(),
                user_id.into(),
                now.into(),
            ])
            .to_owned();
        tx.execute(&audit).await?;

        tx.commit().await
    }

    /// Ambil alih akun yang emailnya belum terverifikasi (satu transaksi, tidak ada perubahan
    /// parsial): password dikosongkan, email ditandai terverifikasi, identitas ditautkan, dan semua
    /// sesi dicabut.
    /// `FORBIDDEN` jika akun tidak ada / sudah terverifikasi / sudah dihapus.
    pub async fn claim_unverified(
        &self,
        user_id: i64,
        issuer: &str,
        subject: &str,
    ) -> Result<(), ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let claim = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::PasswordHash, "")
            .value(UserIden::EmailVerifiedAt, now)
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(user_id))
            .and_where(Expr::col(UserIden::EmailVerifiedAt).is_null())
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();
        if tx.execute(&claim).await? != 1 {
            tx.rollback().await?;
            return Err(ArgusErr::FORBIDDEN);
        }

        tx.execute(&insert_identity(user_id, issuer, subject)).await?;
        revoke_sessions(&mut tx, user_id, now).await?;

        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([
                Expr::cust("NULL"),
                "user.claim_sso".into(),
                user_id.into(),
                now.into(),
            ])
            .to_owned();
        tx.execute(&audit).await?;

        tx.commit().await
    }

    /// User (email terverifikasi, tanpa password) + identitas dibuat dalam satu transaksi.
    pub async fn create_user_with_identity(
        &self,
        email: &str,
        fullname: &str,
        issuer: &str,
        subject: &str,
    ) -> Result<User, ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let q = Query::insert()
            .into_table(Alias::new("users"))
            .columns([
                UserIden::Email,
                UserIden::Fullname,
                UserIden::PasswordHash,
                UserIden::IsActive,
                UserIden::EmailVerifiedAt,
                UserIden::CreatedAt,
                UserIden::UpdatedAt,
            ])
            .values_panic([
                email.into(),
                fullname.into(),
                "".into(),
                true.into(),
                now.into(),
                now.into(),
                now.into(),
            ])
            .returning_all()
            .to_owned();
        let user: User = tx.fetch_one(&q).await?;

        tx.execute(&insert_identity(user.id, issuer, subject)).await?;

        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([
                Expr::cust("NULL"),
                "user.create_sso".into(),
                user.id.into(),
                now.into(),
            ])
            .to_owned();
        tx.execute(&audit).await?;

        tx.commit().await?;
        Ok(user)
    }
}

fn insert_identity(user_id: i64, issuer: &str, subject: &str) -> sea_query::InsertStatement {
    Query::insert()
        .into_table(Alias::new("user_identities"))
        .columns([
            UserIdentityIden::UserId,
            UserIdentityIden::Issuer,
            UserIdentityIden::Subject,
            UserIdentityIden::CreatedAt,
        ])
        .values_panic([user_id.into(), issuer.into(), subject.into(), DbTime::now().into()])
        .to_owned()
}

#[cfg(test)]
mod tests {
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

    use super::*;
    use crate::domain::{dtos::users::CreateUser, entities::users::Users};

    async fn pool(opts: PgPoolOptions, conn: PgConnectOptions) -> Pool {
        Pool::Postgres(
            opts.connect_with(conn.options([("search_path", "application, public")]))
                .await
                .unwrap(),
        )
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn sso_user_is_verified_and_findable_by_identity(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pool = pool(opts, conn).await;
        let ids = UserIdentities { pool: &pool };
        let u = ids.create_user_with_identity("n@corp.id", "N", "iss", "sub1").await.unwrap();
        assert!(u.email_verified_at.is_some());
        assert_eq!(ids.find_user("iss", "sub1").await.unwrap().unwrap().id, u.id);
        assert!(ids.find_user("iss", "other").await.unwrap().is_none());
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn identity_uniqueness_enforced(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pool = pool(opts, conn).await;
        let users = Users { pool: &pool };
        let mk = |e: &str| CreateUser { email: e.into(), fullname: "x".into(), password_hash: "h".into() };
        let a = users.create(mk("a@x.io"), None).await.unwrap();
        let b = users.create(mk("b@x.io"), None).await.unwrap();
        let ids = UserIdentities { pool: &pool };

        ids.link(a.id, "iss", "sub").await.unwrap();
        assert!(ids.link(b.id, "iss", "sub").await.is_err()); // (issuer, subject) sudah dipakai
        assert!(ids.link(a.id, "iss", "sub2").await.is_err()); // user sudah punya identitas issuer ini
        // email beda huruf besar = akun yang sama (UNIQUE lower(email) + lookup case-insensitive)
        assert_eq!(users.find_by_email("A@X.IO").await.unwrap().unwrap().id, a.id);
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn failed_identity_insert_rolls_back_user(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pool = pool(opts, conn).await;
        let ids = UserIdentities { pool: &pool };
        ids.create_user_with_identity("a@corp.id", "A", "iss", "dup").await.unwrap();
        assert!(ids.create_user_with_identity("b@corp.id", "B", "iss", "dup").await.is_err());
        assert!(Users { pool: &pool }.find_by_email("b@corp.id").await.unwrap().is_none());
    }
}
