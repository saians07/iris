use argus::errors::error::ArgusErr;
use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::{
    core::enums::Pool,
    domain::dtos::users::{CreateUser, UpdateUser},
};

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
    pub async fn find_by_id(pool: &PgPool, id: i64) -> Result<Option<User>, ArgusErr> {
        sqlx::query_as!(
            User,
            "SELECT * FROM application.users WHERE id = $1 and deleted_at IS NULL",
            id
        )
        .fetch_optional(pool)
        .await
        .map_err(|e| ArgusErr::operation("Failed to fetch users", e))
    }
    pub async fn find_by_email(&self, email: &str) -> Result<Option<User>, ArgusErr> {
        unimplemented!()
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
