use argus::errors::error::ArgusErr;
use sea_query::{Alias, Cond, DeleteStatement, Expr, ExprTrait, Func, Query, UpdateStatement, enum_def};

use crate::{
    core::{
        database::{Pool, Tx},
        time::DbTime,
    },
    domain::dtos::users::{CreateUser, UpdateUser},
};

#[enum_def]
#[derive(sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub fullname: String,
    pub password_hash: String,
    pub is_active: bool,
    pub email_verified_at: Option<jiff_sqlx::Timestamp>,
    pub created_at: jiff_sqlx::Timestamp,
    pub updated_at: jiff_sqlx::Timestamp,
    pub deleted_at: Option<jiff_sqlx::Timestamp>,
}

impl std::fmt::Debug for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("User")
            .field("id", &self.id)
            .field("email", &self.email)
            .field("fullname", &self.fullname)
            .field("password_hash", &"<redacted>")
            .field("is_active", &self.is_active)
            .field("email_verified_at", &self.email_verified_at)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .field("deleted_at", &self.deleted_at)
            .finish()
    }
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
            .and_where(
                Expr::expr(Func::lower(Expr::col(UserIden::Email)))
                    .eq(Func::lower(Expr::val(email))),
            )
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();

        self.pool.fetch_optional(&query).await
    }
    /// Idempoten: tidak error bila sudah terverifikasi; `NOTFOUND` bila user tidak ada/dihapus.
    pub async fn mark_email_verified(&self, id: i64) -> Result<(), ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let q = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::EmailVerifiedAt, now)
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::EmailVerifiedAt).is_null())
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();
        if tx.execute(&q).await? == 1 {
            let audit = Query::insert()
                .into_table(Alias::new("audit_logs"))
                .columns([
                    Alias::new("actor_id"),
                    Alias::new("event"),
                    Alias::new("ref_id"),
                    Alias::new("created_at"),
                ])
                .values_panic([Expr::cust("NULL"), "user.verify_email".into(), id.into(), now.into()])
                .to_owned();
            tx.execute(&audit).await?;
            return tx.commit().await;
        }
        tx.rollback().await?;

        match self.find_by_id(id).await? {
            Some(_) => Ok(()),
            None => Err(ArgusErr::NOTFOUND),
        }
    }

    /// Verifikasi email sekaligus mengganti password, dalam satu statement bersyarat. `false` tanpa
    /// perubahan apa pun bila akun sudah terverifikasi, nonaktif, dihapus, atau tidak ada.
    /// Semua sesi dicabut di transaksi yang sama.
    pub async fn verify_email_with_password(&self, id: i64, password_hash: &str) -> Result<bool, ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let q = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::PasswordHash, password_hash)
            .value(UserIden::EmailVerifiedAt, now)
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::EmailVerifiedAt).is_null())
            .and_where(Expr::col(UserIden::IsActive).eq(true))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();
        if tx.execute(&q).await? == 0 {
            tx.rollback().await?;
            return Ok(false);
        }
        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([Expr::cust("NULL"), "user.verify_email".into(), id.into(), now.into()])
            .to_owned();
        tx.execute(&audit).await?;
        revoke_sessions(&mut tx, id, now).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Ganti password hanya jika email dan hash saat ini masih `expected_email` dan `expected_hash`, dan
    /// akun aktif: tautan reset di kotak masuk lama tidak boleh menang atas ganti email. Email ikut
    /// ditandai terverifikasi (tanggal verifikasi yang sudah ada dipertahankan). `false` = tidak ada
    /// perubahan. Semua sesi dicabut di transaksi yang sama.
    pub async fn reset_password(
        &self,
        id: i64,
        expected_email: &str,
        expected_hash: &str,
        new_hash: &str,
    ) -> Result<bool, ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let q = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::PasswordHash, new_hash)
            .value(
                UserIden::EmailVerifiedAt,
                Func::coalesce([Expr::col(UserIden::EmailVerifiedAt), Expr::val(now)]),
            )
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::Email).eq(expected_email))
            .and_where(Expr::col(UserIden::PasswordHash).eq(expected_hash))
            .and_where(Expr::col(UserIden::IsActive).eq(true))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();
        if tx.execute(&q).await? == 0 {
            tx.rollback().await?;
            return Ok(false);
        }
        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([Expr::cust("NULL"), "user.reset_password".into(), id.into(), now.into()])
            .to_owned();
        tx.execute(&audit).await?;
        revoke_sessions(&mut tx, id, now).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Ganti password, bersyarat pada `expected_hash`, dan cabut semua sesi di transaksi yang sama.
    pub async fn change_password(&self, id: i64, expected_hash: &str, new_hash: &str) -> Result<bool, ArgusErr> {
        self.update_active(set_password(expected_hash, new_hash), id, "user.change_password", Also::RevokeSessions).await
    }

    /// Rehash password yang SAMA saat login, bersyarat pada `expected_hash`. Sesi tidak dicabut.
    pub async fn replace_password_hash(&self, id: i64, expected_hash: &str, new_hash: &str) -> Result<bool, ArgusErr> {
        self.update_active(set_password(expected_hash, new_hash), id, "user.replace_password_hash", Also::Nothing).await
    }

    /// Ganti email yang sudah dibuktikan pemiliknya, bersyarat pada email dan hash password saat ini.
    /// Identitas SSO dilepas (milik pemegang email lama) dan semua sesi dicabut di transaksi yang
    /// sama.
    ///
    /// Akun lain yang memegang `new_email` dihapus (seperti `delete`) di transaksi yang sama bila aktif dan
    /// belum terverifikasi: kalau tidak, siapa pun bisa memblokir sebuah alamat dengan mendaftarkannya.
    /// Selain itu email milik akun lain menghasilkan error dari indeks unik.
    pub async fn change_email(
        &self,
        id: i64,
        expected_email: &str,
        expected_hash: &str,
        new_email: &str,
    ) -> Result<bool, ArgusErr> {
        let now = DbTime::now();
        let q = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::Email, new_email)
            .value(UserIden::EmailVerifiedAt, now)
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Email).eq(expected_email))
            .and_where(Expr::col(UserIden::PasswordHash).eq(expected_hash))
            .to_owned();
        self.update_active(q, id, "user.change_email", Also::TakeEmail(new_email)).await
    }

    /// Jalankan `q` untuk satu user aktif beserta auditnya dalam satu transaksi. `false` tanpa
    /// perubahan apa pun bila syaratnya tidak terpenuhi.
    async fn update_active(
        &self,
        mut q: UpdateStatement,
        id: i64,
        event: &'static str,
        also: Also<'_>,
    ) -> Result<bool, ArgusErr> {
        let now = DbTime::now();
        q.and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::IsActive).eq(true))
            .and_where(Expr::col(UserIden::DeletedAt).is_null());
        let mut tx = self.pool.begin().await?;
        if let Also::TakeEmail(email) = also {
            // Sebelum `q`, karena indeks uniknya diperiksa per statement. Batal bersama `q`.
            let mut holder = soft_delete(now);
            holder
                .and_where(Expr::expr(Func::lower(Expr::col(UserIden::Email))).eq(Func::lower(Expr::val(email))))
                .and_where(Expr::col(UserIden::Id).ne(id))
                .and_where(Expr::col(UserIden::IsActive).eq(true))
                .and_where(Expr::col(UserIden::EmailVerifiedAt).is_null());
            if let Some(u) = tx.fetch_optional::<_, User>(&holder).await? {
                clean_up_deleted(&mut tx, u.id, None, now).await?;
            }
        }
        if tx.execute(&q).await? == 0 {
            tx.rollback().await?;
            return Ok(false);
        }
        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([Expr::cust("NULL"), event.into(), id.into(), now.into()])
            .to_owned();
        tx.execute(&audit).await?;
        if matches!(also, Also::TakeEmail(_)) {
            tx.execute(&unlink_sso(id)).await?;
        }
        if !matches!(also, Also::Nothing) {
            revoke_sessions(&mut tx, id, now).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub async fn create(&self, data: CreateUser, actor: Option<i64>) -> Result<User, ArgusErr> {
        let now = DbTime::now();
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

        let actor_expr: Expr = match actor { Some(id) => id.into(), None => Expr::cust("NULL") };
        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([
                actor_expr,
                "user.create".into(),
                user.id.into(),
                now.into(),
            ])
            .to_owned();

        tx.execute(&audit).await?;

        tx.commit().await?;

        Ok(user)
    }
    pub async fn update(&self, id: i64, data: UpdateUser, actor: Option<i64>) -> Result<User, ArgusErr> {
        let now = DbTime::now();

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
            .values_panic([
                match actor { Some(id) => id.into(), None => Expr::cust("NULL") },
                "user.update".into(),
                id.into(),
                now.into(),
            ])
            .to_owned();

        let mut tx = self.pool.begin().await?;

        let updated: User = tx.fetch_one(&query).await?;
        tx.execute(&audit).await?;

        // Menonaktifkan akun mencabut semua sesinya (tombstone family + semua token) dalam
        // transaksi yang sama, supaya reaktivasi tidak menghidupkan sesi lama.
        if data.is_active == Some(false) {
            revoke_sessions(&mut tx, id, now).await?;
        }
        tx.commit().await?;

        Ok(updated)
    }
    /// Orang ini keluar: akun dinonaktifkan, password dikosongkan, semua sesi dicabut, dan faktor MFA
    /// dihapus, dalam satu transaksi. Baris user dan identitas SSO disimpan supaya akun SSO-nya tetap
    /// ditolak. Idempoten; `false` bila user tidak ada. Dari aplikasi, panggil
    /// `ArgusAuth::offboard_user`.
    pub async fn offboard(&self, id: i64, actor: Option<i64>) -> Result<bool, ArgusErr> {
        let now = DbTime::now();
        let q = Query::update()
            .table(Alias::new("users"))
            .value(UserIden::IsActive, false)
            .value(UserIden::PasswordHash, "")
            .value(UserIden::UpdatedAt, now)
            .and_where(Expr::col(UserIden::Id).eq(id))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .to_owned();
        let mut tx = self.pool.begin().await?;
        if tx.execute(&q).await? == 0 {
            tx.rollback().await?;
            return Ok(false);
        }
        let audit = Query::insert()
            .into_table(Alias::new("audit_logs"))
            .columns([
                Alias::new("actor_id"),
                Alias::new("event"),
                Alias::new("ref_id"),
                Alias::new("created_at"),
            ])
            .values_panic([
                match actor { Some(id) => id.into(), None => Expr::cust("NULL") },
                "user.offboard".into(),
                id.into(),
                now.into(),
            ])
            .to_owned();
        tx.execute(&audit).await?;
        tx.execute(&delete_mfa_factors(id)).await?;
        revoke_sessions(&mut tx, id, now).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Soft delete: baris dan audit tetap ada, sesi dicabut, identitas SSO dilepas. Email-nya bisa
    /// didaftarkan lagi sebagai akun BARU (id baru). Untuk memblokir seseorang, pakai
    /// `update` dengan `is_active = false`, bukan `delete`.
    pub async fn delete(&self, id: i64, actor: Option<i64>) -> Result<User, ArgusErr> {
        let now = DbTime::now();

        let mut q = soft_delete(now);
        q.and_where(Expr::col(UserIden::Id).eq(id));
        let mut tx = self.pool.begin().await?;
        let user: User = tx.fetch_optional(&q).await?.ok_or(ArgusErr::NOTFOUND)?;
        clean_up_deleted(&mut tx, id, actor, now).await?;
        tx.commit().await?;
        Ok(user)
    }

    /// Hapus (seperti `delete`) akun aktif yang didaftarkan lebih dari `older_than` lalu, tetapi emailnya
    /// tidak pernah diverifikasi dan tidak punya sesi. Minimal 1 hari, supaya tautan verifikasi yang
    /// masih berlaku tidak mati. Mengembalikan jumlah akun yang dihapus.
    ///
    /// Hanya untuk aplikasi yang mewajibkan verifikasi email: di aplikasi lain, akun yang dipakai
    /// tanpa verifikasi ikut terhapus begitu sesinya berakhir.
    pub async fn purge_unverified(&self, older_than: std::time::Duration) -> Result<u64, ArgusErr> {
        if older_than < std::time::Duration::from_secs(86400) {
            return Err(ArgusErr::operation_ori("purge_unverified: older_than must be at least 1 day"));
        }
        let cutoff = jiff::Timestamp::now()
            .checked_sub(older_than)
            .map_err(|e| ArgusErr::operation("purge_unverified: older_than is too large", e))?;
        let mut purged = 0;
        loop {
            // Bertahap, supaya pembersihan besar tidak menahan kunci lama-lama.
            const BATCH: u64 = 200;
            let now = DbTime::now();
            let live = Query::select()
                .column(Alias::new("user_id"))
                .from(Alias::new("refresh_families"))
                .and_where(Expr::col(Alias::new("revoked_at")).is_null())
                .and_where(Expr::col(Alias::new("expires_at")).gt(now))
                .to_owned();
            let stale = Cond::all()
                .add(Expr::col(UserIden::IsActive).eq(true))
                .add(Expr::col(UserIden::EmailVerifiedAt).is_null())
                .add(Expr::col(UserIden::DeletedAt).is_null())
                .add(Expr::col(UserIden::CreatedAt).lt(DbTime(cutoff)))
                .add(Expr::col(UserIden::Id).not_in_subquery(live));
            let batch = Query::select()
                .column(UserIden::Id)
                .from(Alias::new("users"))
                .cond_where(stale.clone())
                .limit(BATCH)
                .to_owned();
            let mut q = soft_delete(now);
            // Syaratnya diulang di luar subquery: akun yang diverifikasi bersamaan tidak boleh terhapus.
            q.and_where(Expr::col(UserIden::Id).in_subquery(batch)).cond_where(stale);
            let mut tx = self.pool.begin().await?;
            let gone: Vec<User> = tx.fetch_all(&q).await?;
            for u in &gone {
                clean_up_deleted(&mut tx, u.id, None, now).await?;
            }
            tx.commit().await?;
            purged += gone.len() as u64;
            if (gone.len() as u64) < BATCH {
                return Ok(purged);
            }
        }
    }
}

/// Yang ikut dikerjakan `update_active` di transaksi yang sama.
enum Also<'a> {
    Nothing,
    RevokeSessions,
    /// Hapus akun aktif belum terverifikasi yang memegang alamat ini, lepas identitas SSO, dan cabut sesi.
    TakeEmail(&'a str),
}

fn soft_delete(now: DbTime) -> UpdateStatement {
    Query::update()
        .table(Alias::new("users"))
        .value(UserIden::DeletedAt, now)
        .value(UserIden::UpdatedAt, now)
        .and_where(Expr::col(UserIden::DeletedAt).is_null())
        .returning_all()
        .to_owned()
}

/// Audit dan pembersihan setelah `soft_delete`. Identitas SSO dilepas supaya pemiliknya bisa membuat akun
/// baru; akun lama tetap tersimpan.
async fn clean_up_deleted(tx: &mut Tx, id: i64, actor: Option<i64>, now: DbTime) -> Result<(), ArgusErr> {
    let audit = Query::insert()
        .into_table(Alias::new("audit_logs"))
        .columns([
            Alias::new("actor_id"),
            Alias::new("event"),
            Alias::new("ref_id"),
            Alias::new("created_at"),
        ])
        .values_panic([
            match actor { Some(id) => id.into(), None => Expr::cust("NULL") },
            "user.delete".into(),
            id.into(),
            now.into(),
        ])
        .to_owned();
    tx.execute(&audit).await?;
    tx.execute(&unlink_sso(id)).await?;
    tx.execute(&delete_mfa_factors(id)).await?;
    revoke_sessions(tx, id, now).await
}

fn set_password(expected_hash: &str, new_hash: &str) -> UpdateStatement {
    Query::update()
        .table(Alias::new("users"))
        .value(UserIden::PasswordHash, new_hash)
        .value(UserIden::UpdatedAt, DbTime::now())
        .and_where(Expr::col(UserIden::PasswordHash).eq(expected_hash))
        .to_owned()
}

fn unlink_sso(id: i64) -> DeleteStatement {
    Query::delete()
        .from_table(Alias::new("user_identities"))
        .and_where(Expr::col(Alias::new("user_id")).eq(id))
        .to_owned()
}

/// Di sini, bukan di `user_mfa_factors`, karena `offboard` dan `delete` harus menghapus faktor MFA
/// juga bila fitur `auth` tidak dinyalakan.
pub(crate) fn delete_mfa_factors(user_id: i64) -> DeleteStatement {
    Query::delete()
        .from_table(Alias::new("user_mfa_factors"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user_id))
        .to_owned()
}

/// Cabut semua sesi user (tombstone family + semua token) di dalam transaksi pemanggil.
pub(crate) async fn revoke_sessions(tx: &mut Tx, id: i64, now: DbTime) -> Result<(), ArgusErr> {
    let fam = Query::update()
        .table(Alias::new("refresh_families"))
        .value(Alias::new("revoked_at"), now)
        .and_where(Expr::col(Alias::new("user_id")).eq(id))
        .and_where(Expr::col(Alias::new("revoked_at")).is_null())
        .to_owned();
    tx.execute(&fam).await?;
    let toks = Query::update()
        .table(Alias::new("refresh_tokens"))
        .value(Alias::new("revoked_at"), now)
        .and_where(Expr::col(Alias::new("user_id")).eq(id))
        .and_where(Expr::col(Alias::new("revoked_at")).is_null())
        .to_owned();
    tx.execute(&toks).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::database::Pool,
        domain::dtos::users::{CreateUser, UpdateUser},
    };
    use argus::errors::error::ArgusErr;
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

    // sqlx::test menyediakan PgPoolOptions + PgConnectOptions agar pool dapat
    // dikustomisasi. search_path di-inject via startup parameter sehingga berlaku
    // untuk SEMUA koneksi dalam pool, bukan hanya satu sesi.
    async fn make_pool(opts: PgPoolOptions, conn: PgConnectOptions) -> sqlx::PgPool {
        opts.connect_with(conn.options([("search_path", "application, public")]))
            .await
            .unwrap()
    }

    // Menyisipkan user aktor tanpa melalui entity layer untuk memenuhi FK di audit_logs.
    async fn seed_actor(pg: &sqlx::PgPool) -> i64 {
        sqlx::query_scalar::<_, i64>(
            "INSERT INTO users (email, fullname, password_hash, created_at, updated_at) \
             VALUES ('__actor@test.internal', 'Actor', 'hash', now(), now()) RETURNING id",
        )
        .fetch_one(pg)
        .await
        .expect("Failed to seed actor user")
    }

    // ── Integration: Users::create ──────────────────────────────────────────

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn create_user_returns_created_user(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let user = users
            .create(
                CreateUser {
                    email: "alice@test.com".to_string(),
                    fullname: "Alice".to_string(),
                    password_hash: "hash".to_string(),
                },
                actor,
            )
            .await
            .unwrap();

        assert_eq!(user.email, "alice@test.com");
        assert_eq!(user.fullname, "Alice");
        assert!(user.is_active);
        assert!(user.deleted_at.is_none());
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn create_duplicate_email_returns_already_exists_error(
        opts: PgPoolOptions,
        conn: PgConnectOptions,
    ) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let make_data = || CreateUser {
            email: "dup@test.com".to_string(),
            fullname: "Dup".to_string(),
            password_hash: "hash".to_string(),
        };

        users.create(make_data(), actor).await.unwrap();
        let err = users.create(make_data(), actor).await.unwrap_err();

        assert!(matches!(err, ArgusErr::Operation { .. }));
        assert!(err.to_string().contains("Data sudah ada"));
    }

    // ── Integration: Users::find_by_id ─────────────────────────────────────

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn find_by_id_returns_matching_user(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let created = users
            .create(
                CreateUser {
                    email: "bob@test.com".to_string(),
                    fullname: "Bob".to_string(),
                    password_hash: "hash".to_string(),
                },
                actor,
            )
            .await
            .unwrap();

        let found = users.find_by_id(created.id).await.unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().id, created.id);
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn find_by_id_returns_none_for_nonexistent_id(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let result = users.find_by_id(99999).await.unwrap();
        assert!(result.is_none());
    }

    // ── Integration: Users::find_by_email ──────────────────────────────────

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn find_by_email_returns_matching_user(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        users
            .create(
                CreateUser {
                    email: "carol@test.com".to_string(),
                    fullname: "Carol".to_string(),
                    password_hash: "hash".to_string(),
                },
                actor,
            )
            .await
            .unwrap();

        let found = users.find_by_email("carol@test.com").await.unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().email, "carol@test.com");
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn find_by_email_returns_none_for_nonexistent_email(
        opts: PgPoolOptions,
        conn: PgConnectOptions,
    ) {
        let pg = make_pool(opts, conn).await;
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let result = users.find_by_email("nobody@test.com").await.unwrap();
        assert!(result.is_none());
    }

    // ── Integration: Users::update ─────────────────────────────────────────

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn update_changes_specified_fields_only(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let user = users
            .create(
                CreateUser {
                    email: "dave@test.com".to_string(),
                    fullname: "Dave".to_string(),
                    password_hash: "hash".to_string(),
                },
                actor,
            )
            .await
            .unwrap();

        let updated = users
            .update(
                user.id,
                UpdateUser {
                    fullname: Some("David".to_string()),
                    is_active: None,
                },
                actor,
            )
            .await
            .unwrap();

        assert_eq!(updated.fullname, "David");
        assert_eq!(updated.email, "dave@test.com");
        assert!(updated.is_active);
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn update_nonexistent_user_returns_notfound(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let err = users
            .update(
                99999,
                UpdateUser {
                    fullname: Some("Ghost".to_string()),
                    is_active: None,
                },
                actor,
            )
            .await
            .unwrap_err();

        assert!(matches!(err, ArgusErr::NOTFOUND));
    }

    // ── Integration: Users::delete ─────────────────────────────────────────

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn delete_sets_deleted_at_on_user(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let user = users
            .create(
                CreateUser {
                    email: "eve@test.com".to_string(),
                    fullname: "Eve".to_string(),
                    password_hash: "hash".to_string(),
                },
                actor,
            )
            .await
            .unwrap();

        let deleted = users.delete(user.id, actor).await.unwrap();
        assert!(deleted.deleted_at.is_some());
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn deleted_user_not_returned_by_find(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let user = users
            .create(
                CreateUser {
                    email: "frank@test.com".to_string(),
                    fullname: "Frank".to_string(),
                    password_hash: "hash".to_string(),
                },
                actor,
            )
            .await
            .unwrap();

        users.delete(user.id, actor).await.unwrap();

        assert!(users.find_by_id(user.id).await.unwrap().is_none());
        assert!(users
            .find_by_email("frank@test.com")
            .await
            .unwrap()
            .is_none());
    }

    #[sqlx::test(migrations = "./migrations_postgres")]
    async fn delete_nonexistent_user_returns_notfound(opts: PgPoolOptions, conn: PgConnectOptions) {
        let pg = make_pool(opts, conn).await;
        let actor = Some(seed_actor(&pg).await);
        let pool = Pool::Postgres(pg);
        let users = Users { pool: &pool };

        let err = users.delete(99999, actor).await.unwrap_err();
        assert!(matches!(err, ArgusErr::NOTFOUND));
    }
}
