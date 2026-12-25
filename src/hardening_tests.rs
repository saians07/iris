//! Perilaku hardening Iris yang harus identik di Postgres dan SQLite.

use argus::auth::{Registration, TokenStore, UserRepository};
use chrono::{Duration, Utc};
use sqlx::{
    SqlitePool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use crate::{
    auth::{IrisTokenStore, IrisUserRepository},
    auth_race_tests::build_auth,
    core::database::Pool,
    domain::{
        dtos::users::UpdateUser,
        entities::{refresh_tokens::RefreshTokens, users::Users},
    },
};

async fn count_event(pool: &Pool, event: &str) -> i64 {
    match pool {
        Pool::Postgres(p) => sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE event = $1")
            .bind(event)
            .fetch_one(p)
            .await
            .unwrap(),
        Pool::SQLite(p) => sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE event = ?")
            .bind(event)
            .fetch_one(p)
            .await
            .unwrap(),
    }
}

async fn hardening(pool: Pool) {
    let repo = IrisUserRepository { pool: pool.clone() };
    let store = IrisTokenStore { pool: pool.clone() };
    let users = Users { pool: &pool };
    let tokens = RefreshTokens { pool: &pool };

    // register dua kali (juga beda huruf besar) lewat stack asli -> bukan error
    let auth = build_auth(&pool, IrisTokenStore { pool: pool.clone() }).await;
    let pw = "correct horse battery 42";
    assert!(matches!(
        auth.register("dup@corp.id", pw, "Dup").await.unwrap(),
        Registration::Created { .. }
    ));
    assert!(matches!(
        auth.register("dup@corp.id", pw, "Dup").await.unwrap(),
        Registration::AwaitingVerification { .. }
    ));
    assert!(matches!(
        auth.register("DUP@Corp.ID", pw, "Dup").await.unwrap(),
        Registration::AwaitingVerification { .. }
    ));

    let dup = repo.find_by_email("dup@corp.id").await.unwrap().unwrap();
    users.mark_email_verified(dup.id).await.unwrap();
    assert!(matches!(
        auth.register("DUP@Corp.ID", pw, "Dup").await.unwrap(),
        Registration::AlreadyRegistered { .. }
    ));

    // link_identity: gagal di tengah -> password tetap utuh, tanpa audit
    let a = repo.create("a@corp.id", "A", "hash-a").await.unwrap();
    let b = repo.create_with_identity("b@corp.id", "B", "iss", "sub-b").await.unwrap();
    assert!(repo.link_identity(a.id, "iss", "sub-b").await.is_err());
    assert_eq!(users.find_by_id(a.id).await.unwrap().unwrap().password_hash, "hash-a");
    assert_eq!(count_event(&pool, "user.link_sso").await, 0);
    // sukses -> password dihapus + audit
    repo.link_identity(a.id, "iss", "sub-a").await.unwrap();
    assert!(users.find_by_id(a.id).await.unwrap().unwrap().password_hash.is_empty());
    assert_eq!(count_event(&pool, "user.link_sso").await, 1);

    // nonaktifkan akun mencabut semua sesi; reaktivasi tidak menghidupkannya kembali
    let fam_exp = Utc::now() + Duration::days(30);
    let exp = Utc::now() + Duration::hours(1);
    store.store(a.id, "fa", fam_exp, "ta1", exp).await.unwrap();
    store.store(a.id, "fa", fam_exp, "ta2", exp).await.unwrap();
    store.store(b.id, "fb", fam_exp, "tb1", exp).await.unwrap();
    users
        .update(a.id, UpdateUser { fullname: None, is_active: Some(false) }, None)
        .await
        .unwrap();
    assert!(store.find("ta1").await.unwrap().unwrap().revoked);
    assert!(store.is_family_revoked("fa").await.unwrap());
    users
        .update(a.id, UpdateUser { fullname: None, is_active: Some(true) }, None)
        .await
        .unwrap();
    assert!(store.consume("ta2").await.unwrap().is_none());
    assert!(store.is_family_revoked("fa").await.unwrap());
    // user nonaktif tidak bisa mendapat sesi baru, dan family-nya tidak tertinggal
    let off = |v| UpdateUser { fullname: None, is_active: Some(v) };
    users.update(a.id, off(false), None).await.unwrap();
    assert_eq!(store.store(a.id, "fz", fam_exp, "tz1", exp).await.unwrap_err().error_code(), 401);
    assert!(tokens.family("fz").await.unwrap().is_none());
    users.update(a.id, off(true), None).await.unwrap();
    // update tanpa menonaktifkan tidak menyentuh sesi user lain
    assert!(!store.find("tb1").await.unwrap().unwrap().revoked);
    users
        .update(b.id, UpdateUser { fullname: Some("B2".into()), is_active: None }, None)
        .await
        .unwrap();
    assert!(!store.find("tb1").await.unwrap().unwrap().revoked);

    // akun terhapus: tidak terbedakan dari email baru, dan pemiliknya bisa mendaftar lagi
    let gone = repo.find_by_email("dup@corp.id").await.unwrap().unwrap();
    store.store(gone.id, "fg", fam_exp, "tg1", exp).await.unwrap();
    users.delete(gone.id, None).await.unwrap();
    assert!(store.find("tg1").await.unwrap().unwrap().revoked);
    assert!(matches!(
        auth.register("Dup@corp.id", pw, "Dup").await.unwrap(),
        Registration::Created { .. }
    ));
    assert_ne!(repo.find_by_email("dup@corp.id").await.unwrap().unwrap().id, gone.id);
    assert!(repo.create("DUP@corp.id", "X", "h").await.is_err(), "tetap unik di antara akun aktif");
    let sso = repo.create_with_identity("sso@corp.id", "S", "iss", "sub-s").await.unwrap();
    users.delete(sso.id, None).await.unwrap();
    assert!(repo.find_by_identity("iss", "sub-s").await.unwrap().is_none());
    let again = repo.create_with_identity("sso@corp.id", "S", "iss", "sub-s").await.unwrap();
    assert_ne!(again.id, sso.id);

    // Debug tidak membocorkan hash password / hash token
    let u = users.find_by_id(a.id).await.unwrap().unwrap();
    let dbg = format!("{:?}", users.find_by_id(b.id).await.unwrap().unwrap());
    assert!(dbg.contains("<redacted>"));
    let _ = u;
    let t = tokens.find("tb1").await.unwrap().unwrap();
    let dbg = format!("{t:?}");
    assert!(dbg.contains("<redacted>") && !dbg.contains("tb1"));
    let c = repo.create("c@corp.id", "C", "SECRET-HASH-VALUE").await.unwrap();
    let dbg = format!("{:?}", users.find_by_id(c.id).await.unwrap().unwrap());
    assert!(!dbg.contains("SECRET-HASH-VALUE"));

    // purge_expired: hanya family yang umurnya sudah lewat; tombstone yang masih berlaku tetap
    store.store(c.id, "old", Utc::now() - Duration::days(1), "to1", exp).await.unwrap();
    store.revoke_family("old").await.unwrap();
    store.store(c.id, "live", fam_exp, "tl1", exp).await.unwrap();
    store.revoke_family("live").await.unwrap();
    assert_eq!(store.purge_expired().await.unwrap(), 1);
    assert!(store.find("to1").await.unwrap().is_none());
    assert!(store.find("tl1").await.unwrap().unwrap().revoked);
    assert!(store.is_family_revoked("live").await.unwrap());
    assert_eq!(store.purge_expired().await.unwrap(), 0);
}

/// Login baru (store) berpacu dengan deaktivasi: setelah keduanya selesai dan akun diaktifkan lagi,
/// tidak boleh ada sesi yang bisa dipakai.
async fn deactivation_race(pool: Pool) {
    let repo = IrisUserRepository { pool: pool.clone() };
    let (fam_exp, exp) = (Utc::now() + Duration::days(30), Utc::now() + Duration::hours(1));
    let set = |v| UpdateUser { fullname: None, is_active: Some(v) };
    let mut survivors = 0;
    for i in 0..200u64 {
        let uid = repo.create(&format!("r{i}@corp.id"), "R", "h").await.unwrap().id;
        let (p1, p2) = (pool.clone(), pool.clone());
        let login = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_micros((i % 10) * 150)).await;
            IrisTokenStore { pool: p1 }.store(uid, &format!("f{i}"), fam_exp, &format!("t{i}"), exp).await
        });
        let off = tokio::spawn(async move { Users { pool: &p2 }.update(uid, set(false), None).await.map(|_| ()) });
        let _ = login.await.unwrap(); // boleh ditolak
        off.await.unwrap().unwrap();
        Users { pool: &pool }.update(uid, set(true), None).await.unwrap();
        let store = IrisTokenStore { pool: pool.clone() };
        survivors += store.consume(&format!("t{i}")).await.unwrap().is_some() as u32;
    }
    println!("RACE deaktivasi vs login: survivors={survivors}/200");
    assert_eq!(survivors, 0);
}

#[sqlx::test(migrations = "./migrations_postgres")]
async fn deactivation_race_postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
    let pg = opts
        .connect_with(conn.options([("search_path", "application, public")]))
        .await
        .unwrap();
    deactivation_race(Pool::Postgres(pg)).await;
}

#[sqlx::test(migrations = false)]
async fn deactivation_race_sqlite(pool: SqlitePool) {
    crate::sqlite_migrator().run(&pool).await.unwrap();
    deactivation_race(Pool::SQLite(pool)).await;
}

#[sqlx::test(migrations = "./migrations_postgres")]
async fn hardening_postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
    let pg = opts
        .connect_with(conn.options([("search_path", "application, public")]))
        .await
        .unwrap();
    hardening(Pool::Postgres(pg)).await;
}

#[sqlx::test(migrations = false)]
async fn hardening_sqlite(pool: SqlitePool) {
    crate::sqlite_migrator().run(&pool).await.unwrap();
    hardening(Pool::SQLite(pool)).await;
}
