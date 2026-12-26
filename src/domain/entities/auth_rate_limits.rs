use std::time::Duration;

use argus::errors::error::ArgusErr;
use sea_query::{Alias, CaseStatement, Expr, ExprTrait, OnConflict, Query, enum_def};

use crate::core::{database::Pool, time::DbTime};

#[enum_def]
#[allow(dead_code)] // hanya untuk nama kolom
pub struct AuthRateLimit {
    pub key: String,
    pub hits: i64,
    pub window_ends_at: jiff_sqlx::Timestamp,
}

pub(crate) struct AuthRateLimits<'a> {
    pub(crate) pool: &'a Pool,
}

impl AuthRateLimits<'_> {
    /// Satu upsert atomik: jendela yang sudah lewat dimulai lagi dari 1, selain itu ditambah 1.
    pub async fn hit(&self, key: &str, window: Duration) -> Result<i64, ArgusErr> {
        let now = DbTime::now();
        let ends = now
            .0
            .checked_add(window)
            .map(DbTime)
            .map_err(|e| ArgusErr::operation("Invalid rate limit window", e))?;
        let current = |c: AuthRateLimitIden| Expr::col((Alias::new("auth_rate_limits"), c));
        let expired = || current(AuthRateLimitIden::WindowEndsAt).lte(now);

        let q = Query::insert()
            .into_table(Alias::new("auth_rate_limits"))
            .columns([
                AuthRateLimitIden::Key,
                AuthRateLimitIden::Hits,
                AuthRateLimitIden::WindowEndsAt,
            ])
            .values_panic([key.into(), 1i64.into(), ends.into()])
            .on_conflict(
                OnConflict::column(AuthRateLimitIden::Key)
                    .value(
                        AuthRateLimitIden::Hits,
                        CaseStatement::new()
                            .case(expired(), 1i64)
                            .finally(current(AuthRateLimitIden::Hits).add(1i64)),
                    )
                    .value(
                        AuthRateLimitIden::WindowEndsAt,
                        CaseStatement::new()
                            .case(expired(), ends)
                            .finally(current(AuthRateLimitIden::WindowEndsAt)),
                    )
                    .to_owned(),
            )
            .returning_col(AuthRateLimitIden::Hits)
            .to_owned();
        let (hits,): (i64,) = self.pool.fetch_one(&q).await?;
        Ok(hits)
    }

    /// Hitungan jendela yang masih berjalan, tanpa menambahnya.
    pub async fn count(&self, key: &str) -> Result<i64, ArgusErr> {
        let q = Query::select()
            .column(AuthRateLimitIden::Hits)
            .from(Alias::new("auth_rate_limits"))
            .and_where(Expr::col(AuthRateLimitIden::Key).eq(key))
            .and_where(Expr::col(AuthRateLimitIden::WindowEndsAt).gt(DbTime::now()))
            .to_owned();
        let row: Option<(i64,)> = self.pool.fetch_optional(&q).await?;
        Ok(row.map_or(0, |(n,)| n))
    }

    pub async fn clear(&self, key: &str) -> Result<(), ArgusErr> {
        let q = Query::delete()
            .from_table(Alias::new("auth_rate_limits"))
            .and_where(Expr::col(AuthRateLimitIden::Key).eq(key))
            .to_owned();
        self.pool.execute(&q).await.map(|_| ())
    }

    pub async fn purge_expired(&self) -> Result<u64, ArgusErr> {
        let q = Query::delete()
            .from_table(Alias::new("auth_rate_limits"))
            .and_where(Expr::col(AuthRateLimitIden::WindowEndsAt).lte(DbTime::now()))
            .to_owned();
        self.pool.execute(&q).await
    }
}
