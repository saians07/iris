use argus::errors::error::ArgusErr;
use chrono::{DateTime, Utc};
use sea_query::{Alias, Expr, ExprTrait, Query, enum_def};

use crate::{
    core::database::Pool,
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
        let query = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("users"))
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();

        self.pool.fetch_optional(&query).await
    }
    pub async fn find_by_email(&self, email: &str) -> Result<Option<User>, ArgusErr> {
        let query = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("users"))
            .and_where(Expr::col(UserIden::Email).eq(email))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();

        self.pool.fetch_optional(&query).await
    }
    pub async fn create(&self, data: CreateUser, actor: i64) -> Result<User, ArgusErr> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;

        let q = Query::insert()
            .into_table(Alias::new("users"))
            .columns([
                UserIden::Email,
                UserIden::Fullname,
                UserIden::PasswordHash,
                UserIden::IsActive,
                UserIden::CreatedAt,
                UserIden::UpdatedAt,
            ])
            .values_panic([
                data.email.into(),
                data.fullname.into(),
                data.password_hash.into(),
                true.into(),
                now.into(),
                now.into(),
            ])
            .returning_all()
            .to_owned();
        let user: User = tx.fetch_one(&q).await?;

        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([
                actor.into(),
                "user.create".into(),
                user.id.into(),
                now.into(),
            ])
            .to_owned();

        tx.execute(&audit).await?;

        tx.commit().await?;

        Ok(user)
    }
    pub async fn update(&self, id: i64, data: UpdateUser, actor: i64) -> Result<User, ArgusErr> {
        let now = Utc::now();

        let mut query = Query::update();
        query
            .table(Alias::new("users"))
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .returning_all();
        if let Some(fullname) = data.fullname {
            query.value(UserIden::Fullname, fullname);
        }
        if let Some(active) = data.is_active {
            query.value(UserIden::IsActive, active);
        }
        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([actor.into(), "user.update".into(), id.into(), now.into()])
            .to_owned();

        let mut tx = self.pool.begin().await?;

        let updated: User = tx.fetch_one(&query).await?;
        tx.execute(&audit).await?;
        tx.commit().await?;

        Ok(updated)
    }
    pub async fn delete(&self, id: i64, actor: i64) -> Result<User, ArgusErr> {
        let now = Utc::now();

        let soft_delete = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::DeletedAt, now)
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .returning_all()
            .to_owned();

        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([actor.into(), "user.delete".into(), id.into(), now.into()])
            .to_owned();

        let mut tx = self.pool.begin().await?;

        let user: User = tx
            .fetch_optional(&soft_delete)
            .await?
            .ok_or(ArgusErr::NOTFOUND)?;

        tx.execute(&audit).await?;

        tx.commit().await?;

        Ok(user)
    }
}
