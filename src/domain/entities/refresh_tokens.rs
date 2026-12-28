use argus::errors::error::ArgusErr;
use jiff::Timestamp;
use sea_query::{Alias, Expr, ExprTrait, OnConflict, Query, enum_def};

use crate::{core::{database::Pool, time::DbTime}, domain::entities::users::UserIden};

#[enum_def]
#[derive(sqlx::FromRow)]
pub struct RefreshToken {
    pub id: i64,
    pub user_id: i64,
    pub family_id: String,
    pub token: String,
    pub expires_at: jiff_sqlx::Timestamp,
    pub revoked_at: Option<jiff_sqlx::Timestamp>,
    pub created_at: jiff_sqlx::Timestamp,
}

impl std::fmt::Debug for RefreshToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefreshToken")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("family_id", &self.family_id)
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("revoked_at", &self.revoked_at)
            .field("created_at", &self.created_at)
            .finish()
    }
}

#[enum_def]
#[derive(Debug, sqlx::FromRow)]
pub struct RefreshFamily {
    pub id: String,
    pub user_id: i64,
    pub expires_at: jiff_sqlx::Timestamp,
    pub revoked_at: Option<jiff_sqlx::Timestamp>,
    pub created_at: jiff_sqlx::Timestamp,
}

pub(crate) struct RefreshTokens<'a> {
    pub(crate) pool: &'a Pool,
}

impl RefreshTokens<'_> {
    /// `token` adalah hash SHA-256 dari refresh token, bukan token mentah.
    /// Family dibuat bila belum ada (umur absolut ditentukan oleh pembuat pertama).
    /// `UNAUTHENTICATED` bila user nonaktif atau sudah dihapus.
    pub async fn create(
        &self,
        user_id: i64,
        family_id: &str,
        family_expires_at: Timestamp,
        token: &str,
        expires_at: Timestamp,
    ) -> Result<(), ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let family = Query::insert()
            .into_table(Alias::new("refresh_families"))
            .columns([
                RefreshFamilyIden::Id,
                RefreshFamilyIden::UserId,
                RefreshFamilyIden::ExpiresAt,
                RefreshFamilyIden::CreatedAt,
            ])
            .values_panic([
                family_id.into(),
                user_id.into(),
                DbTime(family_expires_at).into(),
                now.into(),
            ])
            .on_conflict(OnConflict::column(RefreshFamilyIden::Id).do_nothing().to_owned())
            .to_owned();
        tx.execute(&family).await?;

        // Family yang sudah ada bisa milik user lain: INSERT di atas diam-diam dilewati.
        let own_family = Query::select()
            .column(RefreshFamilyIden::Id)
            .from(Alias::new("refresh_families"))
            .and_where(Expr::col(RefreshFamilyIden::Id).eq(family_id))
            .and_where(Expr::col(RefreshFamilyIden::UserId).eq(user_id))
            .to_owned();
        if tx.fetch_optional::<_, (String,)>(&own_family).await?.is_none() {
            tx.rollback().await?;
            return Err(ArgusErr::UNAUTHENTICATED);
        }

        // Kunci baris user sampai commit, supaya sesi baru tidak lolos dari deaktivasi yang sedang
        // berjalan: deaktivasi yang lebih dulu membuat cek ini gagal, yang belakangan menunggu
        // lalu melihat (dan mencabut) family ini. Di SQLite kuncinya sudah dipegang INSERT di atas.
        let active_user = Query::select()
            .column(UserIden::Id)
            .from(Alias::new("users"))
            .and_where(Expr::col(UserIden::Id).eq(user_id))
            .and_where(Expr::col(UserIden::IsActive).eq(true))
            .and_where(Expr::col(UserIden::DeletedAt).is_null())
            .lock_shared()
            .to_owned();
        if tx.fetch_optional::<_, (i64,)>(&active_user).await?.is_none() {
            tx.rollback().await?;
            return Err(ArgusErr::UNAUTHENTICATED);
        }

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
                DbTime(expires_at).into(),
                now.into(),
            ])
            .to_owned();
        tx.execute(&q).await?;

        tx.commit().await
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
    /// Satu statement atomik. Token milik family yang sudah dicabut TIDAK bisa dikonsumsi,
    /// berapa pun urutan commit-nya terhadap `store`/`revoke_family` yang berjalan bersamaan:
    /// flag family adalah satu-satunya sumber kebenaran.
    pub async fn consume(&self, token: &str) -> Result<Option<RefreshToken>, ArgusErr> {
        let live_families = Query::select()
            .column(RefreshFamilyIden::Id)
            .from(Alias::new("refresh_families"))
            .and_where(Expr::col(RefreshFamilyIden::RevokedAt).is_null())
            .to_owned();
        let q = Query::update()
            .table(Alias::new("refresh_tokens"))
            .value(RefreshTokenIden::RevokedAt, DbTime::now())
            .and_where(Expr::col(RefreshTokenIden::Token).eq(token))
            .and_where(Expr::col(RefreshTokenIden::RevokedAt).is_null())
            .and_where(Expr::col(RefreshTokenIden::FamilyId).in_subquery(live_families))
            .returning_all()
            .to_owned();

        self.pool.fetch_optional(&q).await
    }

    pub async fn family(&self, family_id: &str) -> Result<Option<RefreshFamily>, ArgusErr> {
        let q = Query::select()
            .expr(Expr::cust("*"))
            .from(Alias::new("refresh_families"))
            .and_where(Expr::col(RefreshFamilyIden::Id).eq(family_id))
            .to_owned();

        self.pool.fetch_optional(&q).await
    }

    /// Tombstone family + semua tokennya dalam satu transaksi.
    pub async fn revoke_family(&self, family_id: &str) -> Result<(), ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let fam = Query::update()
            .table(Alias::new("refresh_families"))
            .value(RefreshFamilyIden::RevokedAt, now)
            .and_where(Expr::col(RefreshFamilyIden::Id).eq(family_id))
            .and_where(Expr::col(RefreshFamilyIden::RevokedAt).is_null())
            .to_owned();
        tx.execute(&fam).await?;

        let tokens = Query::update()
            .table(Alias::new("refresh_tokens"))
            .value(RefreshTokenIden::RevokedAt, now)
            .and_where(Expr::col(RefreshTokenIden::FamilyId).eq(family_id))
            .and_where(Expr::col(RefreshTokenIden::RevokedAt).is_null())
            .to_owned();
        tx.execute(&tokens).await?;

        tx.commit().await
    }

    pub async fn revoke_all_for_user(&self, user_id: i64) -> Result<(), ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let fam = Query::update()
            .table(Alias::new("refresh_families"))
            .value(RefreshFamilyIden::RevokedAt, now)
            .and_where(Expr::col(RefreshFamilyIden::UserId).eq(user_id))
            .and_where(Expr::col(RefreshFamilyIden::RevokedAt).is_null())
            .to_owned();
        tx.execute(&fam).await?;

        let tokens = Query::update()
            .table(Alias::new("refresh_tokens"))
            .value(RefreshTokenIden::RevokedAt, now)
            .and_where(Expr::col(RefreshTokenIden::UserId).eq(user_id))
            .and_where(Expr::col(RefreshTokenIden::RevokedAt).is_null())
            .to_owned();
        tx.execute(&tokens).await?;

        tx.commit().await
    }

    /// Hapus family (dan token-tokennya) yang umur absolutnya sudah lewat. Tidak pernah
    /// menghapus lebih awal: tombstone harus bertahan sampai `family_expires_at` agar token
    /// yang bocor tidak bisa dihidupkan kembali. Mengembalikan jumlah family yang dihapus.
    pub async fn purge_expired(&self) -> Result<u64, ArgusErr> {
        let now = DbTime::now();
        let mut tx = self.pool.begin().await?;

        let expired = Query::select()
            .column(RefreshFamilyIden::Id)
            .from(Alias::new("refresh_families"))
            .and_where(Expr::col(RefreshFamilyIden::ExpiresAt).lt(now))
            .to_owned();
        let toks = Query::delete()
            .from_table(Alias::new("refresh_tokens"))
            .and_where(Expr::col(RefreshTokenIden::FamilyId).in_subquery(expired))
            .to_owned();
        tx.execute(&toks).await?;

        let fams = Query::delete()
            .from_table(Alias::new("refresh_families"))
            .and_where(Expr::col(RefreshFamilyIden::ExpiresAt).lt(now))
            .to_owned();
        let n = tx.execute(&fams).await?;

        tx.commit().await?;
        Ok(n)
    }

    /// Family dikenal, milik `user_id`, belum dicabut, dan belum lewat umur absolutnya.
    pub async fn is_family_active(&self, family_id: &str, user_id: i64) -> Result<bool, ArgusErr> {
        Ok(self
            .family(family_id)
            .await?
            .is_some_and(|f| f.user_id == user_id && f.revoked_at.is_none() && f.expires_at.to_jiff() > Timestamp::now()))
    }

    /// Family yang tidak dikenal dianggap belum dicabut.
    pub async fn is_family_revoked(&self, family_id: &str) -> Result<bool, ArgusErr> {
        Ok(self
            .family(family_id)
            .await?
            .is_some_and(|f| f.revoked_at.is_some()))
    }
}
