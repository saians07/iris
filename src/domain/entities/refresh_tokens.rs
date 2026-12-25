use argus::errors::error::ArgusErr;
use chrono::{DateTime, Utc};
use sea_query::{Alias, Expr, ExprTrait, Query, enum_def};

use crate::core::database::Pool;

#[enum_def]
#[derive(Debug, sqlx::FromRow)]
pub struct RefreshToken {
    pub id: i64,
    pub user_id: i64,
    pub family_id: String,
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub(crate) struct RefreshTokens<'a> {
    pub(crate) pool: &'a Pool,
}

impl RefreshTokens<'_> {
    /// `token` adalah hash SHA-256 dari refresh token, bukan token mentah.
    pub async fn create(
        &self,
        user_id: i64,
        family_id: &str,
        token: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), ArgusErr> {
        let now = Utc::now();
        let q = Query::insert()
            .into_table(Alias::new("refresh_tokens"))
            .columns([
                RefreshTokenIden::UserId,
                RefreshTokenIden::FamilyId,
                RefreshTokenIden::Token,
                RefreshTokenIden::ExpiresAt,
                RefreshTokenIden::CreatedAt,
            ])
            .values_panic([
                user_id.into(),
                family_id.into(),
                token.into(),
                expires_at.into(),
                now.into(),
            ])
            .to_owned();

        self.pool.execute(&q).await?;
        Ok(())
    }

    /// Mengembalikan token apa pun statusnya (termasuk yang sudah dicabut).
    pub async fn find(&self, token: &str) -> Result<Option<RefreshToken>, ArgusErr> {
        let q = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("refresh_tokens"))
            .and_where(Expr::col(RefreshTokenIden::Token).eq(token))
            .to_owned();

        self.pool.fetch_optional(&q).await
    }

    /// Atomik: satu statement `UPDATE ... WHERE revoked_at IS NULL RETURNING *`.
    /// Dari N pemanggil paralel, hanya satu yang mendapat `Some`.
    pub async fn consume(&self, token: &str) -> Result<Option<RefreshToken>, ArgusErr> {
        let q = Query::update()
            .table(Alias::new("refresh_tokens"))
            .value(RefreshTokenIden::RevokedAt, Utc::now())
            .and_where(Expr::col(RefreshTokenIden::Token).eq(token))
            .and_where(Expr::col(RefreshTokenIden::RevokedAt).is_null())
            .returning_all()
            .to_owned();

        self.pool.fetch_optional(&q).await
    }

    pub async fn revoke_family(&self, family_id: &str) -> Result<(), ArgusErr> {
        let q = Query::update()
            .table(Alias::new("refresh_tokens"))
            .value(RefreshTokenIden::RevokedAt, Utc::now())
            .and_where(Expr::col(RefreshTokenIden::FamilyId).eq(family_id))
            .and_where(Expr::col(RefreshTokenIden::RevokedAt).is_null())
            .to_owned();

        self.pool.execute(&q).await?;
        Ok(())
    }

    pub async fn revoke_all_for_user(&self, user_id: i64) -> Result<(), ArgusErr> {
        let q = Query::update()
            .table(Alias::new("refresh_tokens"))
            .value(RefreshTokenIden::RevokedAt, Utc::now())
            .and_where(Expr::col(RefreshTokenIden::UserId).eq(user_id))
            .and_where(Expr::col(RefreshTokenIden::RevokedAt).is_null())
            .to_owned();

        self.pool.execute(&q).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Duration;
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

    use super::*;
    use crate::domain::{dtos::users::CreateUser, entities::users::Users};

    async fn setup(opts: PgPoolOptions, conn: PgConnectOptions) -> (Arc<Pool>, i64) {
        let pg = opts
            .connect_with(conn.options([("search_path", "application, public")]))
            .await
            .unwrap();
        let pool = Arc::new(Pool::Postgres(pg));
        let user = Users { pool: &pool }
            .create(
                CreateUser { email: "a@test.com".into(), fullname: "A".into(), password_hash: "h".into() },
                None,
            )
            .await
            .unwrap();
        (pool, user.id)
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn consume_is_atomic_under_concurrency(opts: PgPoolOptions, conn: PgConnectOptions) {
        let (pool, uid) = setup(opts, conn).await;
        RefreshTokens { pool: &pool }
            .create(uid, "fam", "hash1", Utc::now() + Duration::hours(1))
            .await
            .unwrap();

        let mut tasks = Vec::new();
        for _ in 0..10 {
            let pool = pool.clone();
            tasks.push(tokio::spawn(async move {
                RefreshTokens { pool: &pool }.consume("hash1").await.unwrap().is_some()
            }));
        }
        let mut winners = 0;
        for t in tasks {
            winners += t.await.unwrap() as u32;
        }
        assert_eq!(winners, 1);

        let t = RefreshTokens { pool: &pool }.find("hash1").await.unwrap().unwrap();
        assert!(t.revoked_at.is_some());
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn revoke_family_revokes_all_tokens_in_family_only(opts: PgPoolOptions, conn: PgConnectOptions) {
        let (pool, uid) = setup(opts, conn).await;
        let rt = RefreshTokens { pool: &pool };
        let exp = Utc::now() + Duration::hours(1);
        rt.create(uid, "fam-a", "t1", exp).await.unwrap();
        rt.create(uid, "fam-a", "t2", exp).await.unwrap();
        rt.create(uid, "fam-b", "t3", exp).await.unwrap();

        rt.revoke_family("fam-a").await.unwrap();

        assert!(rt.find("t1").await.unwrap().unwrap().revoked_at.is_some());
        assert!(rt.find("t2").await.unwrap().unwrap().revoked_at.is_some());
        assert!(rt.find("t3").await.unwrap().unwrap().revoked_at.is_none());
    }
}
