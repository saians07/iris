use argus::{
    auth::{MfaKind, MfaRecord},
    errors::error::ArgusErr,
};
use sea_query::{Alias, DeleteStatement, Expr, ExprTrait, Order, Query, enum_def};

use crate::core::{database::Pool, time::DbTime};

#[enum_def]
#[derive(sqlx::FromRow)]
pub struct UserMfaFactor {
    pub id: String,
    pub user_id: i64,
    pub kind: String,
    pub name: String,
    pub data: String,
    pub created_at: jiff_sqlx::Timestamp,
}

pub(crate) struct UserMfaFactors<'a> {
    pub(crate) pool: &'a Pool,
}

impl UserMfaFactors<'_> {
    pub async fn list(&self, user_id: i64) -> Result<Vec<MfaRecord>, ArgusErr> {
        let q = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("user_mfa_factors"))
            .and_where(Expr::col(UserMfaFactorIden::UserId).eq(user_id))
            .order_by(UserMfaFactorIden::CreatedAt, Order::Asc)
            .to_owned();
        let rows: Vec<UserMfaFactor> = self.pool.fetch_all(&q).await?;
        rows.into_iter()
            .map(|r| {
                Ok(MfaRecord {
                    // Baris yang tidak dikenal harus menjadi error, bukan dilewati: melewatinya bisa
                    // membuat user terlihat tidak memakai MFA.
                    kind: MfaKind::parse(&r.kind).ok_or_else(|| ArgusErr::operation_ori("Unknown MFA factor kind"))?,
                    id: r.id,
                    user_id: r.user_id,
                    name: r.name,
                    data: r.data,
                    created_at: r.created_at.to_jiff(),
                })
            })
            .collect()
    }

    pub async fn insert(&self, r: MfaRecord) -> Result<(), ArgusErr> {
        let q = Query::insert()
            .into_table(Alias::new("user_mfa_factors"))
            .columns([
                UserMfaFactorIden::Id,
                UserMfaFactorIden::UserId,
                UserMfaFactorIden::Kind,
                UserMfaFactorIden::Name,
                UserMfaFactorIden::Data,
                UserMfaFactorIden::CreatedAt,
            ])
            .values_panic([
                r.id.into(),
                r.user_id.into(),
                r.kind.as_str().into(),
                r.name.into(),
                r.data.into(),
                DbTime(r.created_at).into(),
            ])
            .to_owned();
        self.pool.execute(&q).await.map(|_| ())
    }

    /// Satu statement bersyarat: dari N pemanggil paralel hanya satu yang mendapat `true`.
    pub async fn replace_data(&self, id: &str, expected: &str, new: &str) -> Result<bool, ArgusErr> {
        let q = Query::update()
            .table(Alias::new("user_mfa_factors"))
            .value(UserMfaFactorIden::Data, new)
            .and_where(Expr::col(UserMfaFactorIden::Id).eq(id))
            .and_where(Expr::col(UserMfaFactorIden::Data).eq(expected))
            .to_owned();
        Ok(self.pool.execute(&q).await? == 1)
    }

    pub async fn remove(&self, user_id: i64, id: &str) -> Result<bool, ArgusErr> {
        let mut q = delete_all(user_id);
        q.and_where(Expr::col(UserMfaFactorIden::Id).eq(id));
        Ok(self.pool.execute(&q).await? == 1)
    }

    pub async fn remove_all(&self, user_id: i64) -> Result<(), ArgusErr> {
        self.pool.execute(&delete_all(user_id)).await.map(|_| ())
    }
}

/// Juga dipakai di dalam transaksi `Users::delete` dan `Users::offboard`.
pub(crate) fn delete_all(user_id: i64) -> DeleteStatement {
    Query::delete()
        .from_table(Alias::new("user_mfa_factors"))
        .and_where(Expr::col(UserMfaFactorIden::UserId).eq(user_id))
        .to_owned()
}
