use argus::errors::error::ArgusErr;
use chrono::{DateTime, Utc};
use sea_query::{
    Alias, Expr, ExprTrait, Iden, PostgresQueryBuilder, Query, SqliteQueryBuilder, enum_def,
};
use sea_query_sqlx::{SqlxBinder, SqlxValues};
use sqlx::PgPool;

use crate::{
    core::{enums::Pool, helper::fetch_optional},
    domain::dtos::users::{CreateUser, UpdateUser},
};

#[enum_def]
#[derive(Debug, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub fullname: String,
    pub password_hash: String,
    pub is_active: bool,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub struct Users<'a> {
    pub(crate) pool: &'a Pool,
}

impl Users<'_> {
    pub async fn find_by_id(&self, id: i64) -> Result<Option<User>, ArgusErr> {
        let q = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("users"))
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();

        fetch_optional(&q, self.pool).await
    }
    pub async fn find_by_email(&self, email: &str) -> Result<Option<User>, ArgusErr> {
        let query = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("users"))
            .and_where(Expr::col(UserIden::Email).eq(email))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();

        fetch_optional(&query, self.pool).await
    }
    pub async fn create(&self, data: CreateUser) -> Result<User, ArgusErr> {
        unimplemented!()
    }
    pub async fn update(&self, id: i64, data: UpdateUser) -> Result<User, ArgusErr> {
        unimplemented!()
    }
    pub async fn delete(&self, id: i64) -> Result<(), ArgusErr> {
        unimplemented!()
    }
}
