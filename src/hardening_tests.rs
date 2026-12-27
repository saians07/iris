//! Perilaku hardening Iris yang harus identik di Postgres dan SQLite.

use argus::auth::{RateLimiter, Registration, TokenStore, UserRepository};
use jiff::{SignedDuration, Timestamp};
use sqlx::{
    SqlitePool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use crate::{
    auth::{IrisMfaStore, IrisRateLimiter, IrisTokenStore, IrisUserRepository},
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

/// Ban permanen (100 tahun) tersimpan dan terbaca benar di kedua backend.
async fn limiter_probe(pool: &Pool) {
    let l = IrisRateLimiter { pool: pool.clone() };
    l.hit("perm", argus::auth::PERMANENT_BAN).await.unwrap();
    l.purge_expired().await.unwrap();
    assert_eq!(l.count("perm").await.unwrap(), 1);
    assert_eq!(l.count("tidak-ada").await.unwrap(), 0);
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
    assert!(repo.link_identity(a.id, &a.email, "iss", "sub-b").await.is_err());
    assert_eq!(users.find_by_id(a.id).await.unwrap().unwrap().password_hash, "hash-a");
    assert_eq!(count_event(&pool, "user.link_sso").await, 0);
    // sukses -> password dihapus + audit
    repo.link_identity(a.id, &a.email, "iss", "sub-a").await.unwrap();
    assert!(users.find_by_id(a.id).await.unwrap().unwrap().password_hash.is_empty());
    assert_eq!(count_event(&pool, "user.link_sso").await, 1);

    // nonaktifkan akun mencabut semua sesi; reaktivasi tidak menghidupkannya kembali
    let fam_exp = Timestamp::now() + SignedDuration::from_hours(30 * 24);
    let exp = Timestamp::now() + SignedDuration::from_hours(1);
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

    // reset password lewat stack asli, pada akun SSO tanpa password
    let verified_at = users.find_by_id(again.id).await.unwrap().unwrap().email_verified_at;
    store.store(again.id, "fr", fam_exp, "tr1", exp).await.unwrap();
    let t1 = auth.request_password_reset("SSO@corp.id").await.unwrap().unwrap();
    let t2 = auth.request_password_reset("sso@corp.id").await.unwrap().unwrap();
    let (r1, r2) = tokio::join!(auth.reset_password(&t1, pw), auth.reset_password(&t2, pw));
    assert!(r1.is_ok() ^ r2.is_ok(), "hanya satu token yang boleh menang");
    assert_eq!(auth.reset_password(&t1, pw).await.err().unwrap().error_code(), 401);
    assert_eq!(count_event(&pool, "user.reset_password").await, 1);
    assert!(store.find("tr1").await.unwrap().unwrap().revoked);
    assert!(auth.login("sso@corp.id", pw, None).await.is_ok());
    assert_eq!(repo.find_by_identity("iss", "sub-s").await.unwrap().unwrap().id, again.id);
    assert_eq!(users.find_by_id(again.id).await.unwrap().unwrap().email_verified_at, verified_at);
    // akun belum terverifikasi: reset sekaligus memverifikasi email
    let pend = repo.create("pend@corp.id", "P", "old").await.unwrap();
    assert!(!repo.reset_password(pend.id, "pend@corp.id", "salah", "new").await.unwrap());
    assert!(!repo.reset_password(pend.id, "lama@corp.id", "old", "new").await.unwrap(), "email sudah berganti");
    assert!(repo.reset_password(pend.id, "pend@corp.id", "old", "new").await.unwrap());
    assert!(repo.find_by_id(pend.id).await.unwrap().unwrap().email_verified);
    users.update(pend.id, off(false), None).await.unwrap();
    assert!(!repo.reset_password(pend.id, "pend@corp.id", "new", "newer").await.unwrap(), "nonaktif");

    // ganti password & email lewat stack asli
    let u = users.find_by_id(again.id).await.unwrap().unwrap();
    let pw2 = "another horse battery 43";
    let at = auth.login("sso@corp.id", pw, None).await.unwrap().without_mfa().unwrap().access_token;
    assert_eq!(auth.change_password(&at, "salah-sekali", pw2, None).await.err().unwrap().error_code(), 401);
    let mine = auth.change_password(&at, pw, pw2, None).await.unwrap();
    assert!(auth.refresh(&mine.refresh_token).await.is_ok());
    let email_proof = async || argus::auth::MfaProof { token: auth.request_email_proof(&mine.access_token, pw2).await.unwrap().token, response: argus::auth::MfaResponse::Email };
    let proof = email_proof().await;
    let ce = auth.request_email_change(&mine.access_token, pw2, "moved@corp.id", Some(&proof)).await.unwrap().unwrap();
    assert_eq!(auth.request_email_change(&mine.access_token, pw2, "B@corp.id", Some(&proof)).await.unwrap_err().error_code(), 401, "bukti sekali pakai");
    assert!(auth.request_email_change(&mine.access_token, pw2, "B@corp.id", Some(&email_proof().await)).await.unwrap().is_none(), "sudah dipakai");
    assert_eq!(auth.confirm_email_change(&mine.access_token, &ce).await.unwrap().old_email, "sso@corp.id");
    assert!(auth.login("moved@corp.id", pw2, None).await.is_ok());
    assert!(repo.find_by_identity("iss", "sub-s").await.unwrap().is_none(), "SSO lama dilepas");
    let hash = users.find_by_id(u.id).await.unwrap().unwrap().password_hash;
    assert!(repo.change_email(u.id, "moved@corp.id", &hash, "B@corp.id").await.is_err(), "indeks unik");
    assert!(!repo.change_email(u.id, "bukan@corp.id", &hash, "z@corp.id").await.unwrap());
    assert!(!repo.change_email(u.id, "moved@corp.id", "hash-lama", "z@corp.id").await.unwrap());
    assert_eq!(count_event(&pool, "user.change_email").await, 1);

    // limiter DB: purge hanya menghapus jendela yang sudah lewat
    let minute = std::time::Duration::from_secs(60);
    let limiter = IrisRateLimiter { pool: pool.clone() };
    limiter.hit("k", minute).await.unwrap();
    let short = std::time::Duration::from_millis(30);
    limiter.hit("s", short).await.unwrap();
    tokio::time::sleep(short * 2).await;
    assert_eq!(limiter.purge_expired().await.unwrap(), 1, "hanya yang kedaluwarsa");
    assert_eq!(limiter.hit("k", minute).await.unwrap(), 2);
    let mut codes = Vec::new();
    for _ in 0..12 {
        codes.push(auth.login("nobody@corp.id", "wrong-password", None).await.err().unwrap().error_code());
    }
    assert_eq!(codes, [vec![401; 10], vec![429; 2]].concat());

    // verify_token_strict lewat database asli
    let s1 = auth.login("moved@corp.id", pw2, None).await.unwrap().without_mfa().unwrap();
    let s2 = auth.login("moved@corp.id", pw2, None).await.unwrap().without_mfa().unwrap();
    assert_eq!(auth.verify_token_strict(&s1.access_token).await.unwrap().sub, u.id);
    auth.logout(&s1.refresh_token).await.unwrap();
    assert_eq!(auth.verify_token_strict(&s1.access_token).await.unwrap_err().error_code(), 401);
    assert!(auth.verify_token_strict(&s2.access_token).await.is_ok());
    users.update(u.id, off(false), None).await.unwrap();
    assert_eq!(auth.verify_token_strict(&s2.access_token).await.unwrap_err().error_code(), 401);
    users.update(u.id, off(true), None).await.unwrap();
    assert!(auth.verify_token_strict(&s2.access_token).await.is_err(), "tidak hidup lagi");
    assert!(!store.is_family_active("tidak-ada", b.id).await.unwrap());
    store.store(b.id, "lewat", Timestamp::now() - SignedDuration::from_secs(5), "tx1", exp).await.unwrap();
    assert!(!store.is_family_active("lewat", b.id).await.unwrap());
    assert_eq!(store.purge_expired().await.unwrap(), 1);

    // ban IP bertahan di database dan tidak ikut terhapus oleh purge
    let codes: Vec<i32> = {
        let mut v = Vec::new();
        for _ in 0..301 {
            v.push(auth.throttle_client("203.0.113.7").await.err().map_or(200, |e| e.error_code()));
        }
        v
    };
    assert_eq!((codes[99], codes[100], codes[299], codes[300]), (200, 429, 429, 403));
    limiter_probe(&pool).await;
    assert_eq!(auth.throttle_client("203.0.113.7").await.unwrap_err().error_code(), 403);
    auth.unban_client("203.0.113.7").await.unwrap();
    assert!(auth.throttle_client("203.0.113.7").await.is_ok());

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
    store.store(c.id, "old", Timestamp::now() - SignedDuration::from_hours(24), "to1", exp).await.unwrap();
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
    let (fam_exp, exp) = (Timestamp::now() + SignedDuration::from_hours(30 * 24), Timestamp::now() + SignedDuration::from_hours(1));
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

/// Waktu harus kembali sama persis (presisi mikrodetik) dan dibandingkan dengan benar di kedua database.
async fn timestamps(pool: Pool) {
    let repo = IrisUserRepository { pool: pool.clone() };
    let store = IrisTokenStore { pool: pool.clone() };
    let uid = repo.create("t@corp.id", "T", "h").await.unwrap().id;
    let base = Timestamp::from_second(Timestamp::now().as_second() + 3600).unwrap();
    for (i, micros) in [0, 100_000, 120_000, 123_000, 123_456, 999_999].into_iter().enumerate() {
        let t = base + SignedDuration::from_micros(micros);
        store.store(uid, &format!("f{i}"), t, &format!("t{i}"), t).await.unwrap();
        let got = store.find(&format!("t{i}")).await.unwrap().unwrap();
        assert_eq!((got.expires_at, got.family_expires_at), (t, t));
    }
}

#[sqlx::test(migrations = "./migrations_postgres")]
async fn timestamps_postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
    let pg = opts
        .connect_with(conn.options([("search_path", "application, public")]))
        .await
        .unwrap();
    timestamps(Pool::Postgres(pg)).await;
}

#[sqlx::test(migrations = false)]
async fn timestamps_sqlite(db: SqlitePool) {
    crate::sqlite_migrator().run(&db).await.unwrap();
    timestamps(Pool::SQLite(db.clone())).await;

    // urutan teks = urutan waktu, dan semua jalur tulis memakai panjang yang sama
    let by_text: Vec<String> = sqlx::query_scalar("SELECT id FROM refresh_families ORDER BY expires_at")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(by_text, ["f0", "f1", "f2", "f3", "f4", "f5"]);
    let lens: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT length(t) FROM (SELECT expires_at t FROM refresh_families
         UNION SELECT created_at FROM refresh_families UNION SELECT expires_at FROM refresh_tokens
         UNION SELECT created_at FROM users UNION SELECT updated_at FROM users
         UNION SELECT created_at FROM audit_logs)",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(lens, [30]);

    // nilai default kolom (strftime) dan baris lama yang ditulis chrono tetap terbaca
    let users = Users { pool: &Pool::SQLite(db.clone()) };
    for (email, col) in [("d@corp.id", "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')"), ("o@corp.id", "'2026-12-26T01:02:03.123456789+00:00'")] {
        let sql = format!(
            "INSERT INTO users (email, fullname, password_hash, is_active, created_at, updated_at)
             VALUES ('{email}', 'X', 'h', 1, {col}, {col})"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&db).await.unwrap();
        let u = users.find_by_email(email).await.unwrap().unwrap();
        if email.starts_with('o') {
            assert_eq!(u.created_at.to_jiff().to_string(), "2026-12-26T01:02:03.123456789Z");
        }
    }
}

fn totp_code(secret: &str) -> String {
    totp_rs::Builder::new()
        .with_secret(totp_rs::Secret::try_from_base32(secret).unwrap())
        .build_noncompliant()
        .generate_current()
        .to_string()
}

/// MFA, konfirmasi ulang, dan offboarding lewat stack asli di database asli.
async fn mfa_and_offboarding(pool: Pool) {
    use argus::auth::{LoginOutcome, MfaProof, MfaResponse, MfaStore};
    let auth = std::sync::Arc::new(build_auth(&pool, IrisTokenStore { pool: pool.clone() }).await);
    let store = IrisMfaStore { pool: pool.clone() };
    let users = Users { pool: &pool };
    let (mail, pw) = ("mfa@corp.id", "correct horse battery 42");
    auth.register(mail, pw, "M").await.unwrap();
    let uid = users.find_by_email(mail).await.unwrap().unwrap().id;
    users.mark_email_verified(uid).await.unwrap();
    let at = auth.login(mail, pw, None).await.unwrap().without_mfa().unwrap().access_token;

    let proof = argus::auth::MfaProof { token: auth.request_email_proof(&at, pw).await.unwrap().token, response: argus::auth::MfaResponse::Email };
    let e = auth.begin_totp_enrollment(&at, pw, Some(&proof)).await.unwrap();
    let done = auth.finish_totp_enrollment(&at, &e.token, &totp_code(&e.secret), "HP").await.unwrap();
    assert_eq!(auth.verify_token_strict(&at).await.unwrap_err().error_code(), 401, "sesi lama dicabut");
    let at = done.session.unwrap().access_token;
    // mundurkan last_step: seolah-olah 30 detik berlalu
    let rewind = async || {
        let r = store.list(uid).await.unwrap().into_iter().find(|r| r.id == done.factor_id).unwrap();
        let cut = r.data.find("\"last_step\":").unwrap();
        assert!(store.replace_data(&r.id, &r.data, &format!("{}\"last_step\":0}}", &r.data[..cut])).await.unwrap());
    };
    rewind().await;

    // satu kode dipakai paralel di 8 challenge berbeda -> tepat satu yang lolos
    let mut tokens = Vec::new();
    for _ in 0..8 {
        let LoginOutcome::MfaRequired(c) = auth.login(mail, pw, None).await.unwrap() else { panic!("MFA dilewati") };
        tokens.push(c.token);
    }
    // dihitung sekali: login di atas bisa melewati pergantian kode 30 detik
    let code = totp_code(&e.secret);
    let mut tasks = Vec::new();
    for token in tokens {
        let proof = MfaProof { token, response: MfaResponse::Totp { code: code.clone() } };
        let auth = auth.clone();
        tasks.push(tokio::spawn(async move { auth.complete_mfa(&proof).await.is_ok() }));
    }
    let mut ok = 0;
    for t in tasks {
        ok += t.await.unwrap() as u32;
    }
    assert_eq!(ok, 1);

    // satu kode pemulihan, juga paralel
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let LoginOutcome::MfaRequired(c) = auth.login(mail, pw, None).await.unwrap() else { panic!("MFA dilewati") };
        let proof = MfaProof { token: c.token, response: MfaResponse::RecoveryCode { code: done.recovery_codes[0].clone() } };
        let auth = auth.clone();
        tasks.push(tokio::spawn(async move { auth.complete_mfa(&proof).await.is_ok() }));
    }
    let mut ok = 0;
    for t in tasks {
        ok += t.await.unwrap() as u32;
    }
    assert_eq!(ok, 1);
    let status = auth.mfa_status(uid).await.unwrap();
    assert_eq!((status.factors.len(), status.recovery_codes_left), (1, 9));

    // id unik antar user, dan penghapusan hanya untuk pemiliknya
    let other = users.create(crate::domain::dtos::users::CreateUser { email: "o@corp.id".into(), fullname: "O".into(), password_hash: "h".into() }, None).await.unwrap().id;
    let mut stolen = store.list(uid).await.unwrap().remove(0);
    stolen.user_id = other;
    assert!(store.insert(stolen.clone()).await.is_err());
    assert!(!store.remove(other, &stolen.id).await.unwrap());

    rewind().await;
    let c = auth.mfa_challenge(&at).await.unwrap().unwrap();
    let proof = MfaProof { token: c.token, response: MfaResponse::Totp { code: totp_code(&e.secret) } };
    assert_eq!(auth.confirm_action(&at, pw, None).await.unwrap_err().error_code(), 401);
    assert_eq!(auth.confirm_action(&at, pw, Some(&proof)).await.unwrap().sub, uid);

    auth.offboard_user(uid).await.unwrap();
    auth.offboard_user(uid).await.unwrap();
    assert_eq!(auth.offboard_user(9_999_999).await.unwrap_err().error_code(), 404);
    let u = users.find_by_id(uid).await.unwrap().unwrap();
    assert!(!u.is_active && u.password_hash.is_empty());
    assert!(store.list(uid).await.unwrap().is_empty());
    assert_eq!(auth.verify_token_strict(&at).await.unwrap_err().error_code(), 401);
    assert_eq!(count_event(&pool, "user.offboard").await, 2);

    // Users::offboard sendiri (tanpa Argus) sudah membersihkan semuanya; delete juga
    for by_delete in [false, true] {
        let r = argus::auth::MfaRecord { user_id: other, id: format!("x{by_delete}"), ..stolen.clone() };
        store.insert(r).await.unwrap();
        if by_delete {
            users.delete(other, None).await.unwrap();
        } else {
            assert!(users.offboard(other, Some(uid)).await.unwrap());
        }
        assert!(store.list(other).await.unwrap().is_empty());
    }
}

#[sqlx::test(migrations = "./migrations_postgres")]
async fn mfa_and_offboarding_postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
    let pg = opts
        .connect_with(conn.options([("search_path", "application, public")]))
        .await
        .unwrap();
    mfa_and_offboarding(Pool::Postgres(pg)).await;
}

#[sqlx::test(migrations = false)]
async fn mfa_and_offboarding_sqlite(pool: SqlitePool) {
    crate::sqlite_migrator().run(&pool).await.unwrap();
    mfa_and_offboarding(Pool::SQLite(pool)).await;
}

async fn purging_unverified_accounts(pool: Pool) {
    let (repo, store) = (IrisUserRepository { pool: pool.clone() }, IrisTokenStore { pool: pool.clone() });
    let users = Users { pool: &pool };
    let day = std::time::Duration::from_secs(86400);
    let age = async |id: i64, days: i64| {
        let at = Timestamp::now() - SignedDuration::from_hours(days * 24);
        match &pool {
            Pool::Postgres(p) => {
                sqlx::query("UPDATE users SET created_at = $1 WHERE id = $2").bind(jiff_sqlx::Timestamp::from(at)).bind(id).execute(p).await.unwrap();
            }
            Pool::SQLite(p) => {
                sqlx::query("UPDATE users SET created_at = ? WHERE id = ?").bind(format!("{at:.9}")).bind(id).execute(p).await.unwrap();
            }
        }
    };
    let make = async |name: &str, days: i64| {
        let id = repo.create(&format!("{name}@corp.id"), "N", "h").await.unwrap().id;
        age(id, days).await;
        id
    };
    let exp = Timestamp::now() + SignedDuration::from_hours(24);

    let fresh = make("baru", 6).await;
    let verified = make("verified", 30).await;
    users.mark_email_verified(verified).await.unwrap();
    let blocked = make("blocked", 30).await;
    users.offboard(blocked, None).await.unwrap();
    let signed_in = make("dipakai", 30).await;
    store.store(signed_in, "hidup", exp, "th", exp).await.unwrap();
    let logged_out = make("keluar", 30).await;
    store.store(logged_out, "mati", exp, "tm", exp).await.unwrap();
    store.revoke_family("mati").await.unwrap();
    // lebih dari satu tahap
    let mut stale = vec![logged_out];
    for i in 0..205 {
        stale.push(make(&format!("lama{i}"), 8).await);
    }

    assert!(repo.purge_unverified(day - std::time::Duration::from_secs(1)).await.is_err());
    assert_eq!(repo.purge_unverified(day * 7).await.unwrap(), stale.len() as u64);
    assert_eq!(repo.purge_unverified(day * 7).await.unwrap(), 0);
    for id in [fresh, verified, blocked, signed_in] {
        assert!(repo.find_by_id(id).await.unwrap().is_some(), "{id}");
    }
    for id in &stale {
        assert!(repo.find_by_id(*id).await.unwrap().is_none(), "{id}");
    }
    assert_eq!(count_event(&pool, "user.delete").await, stale.len() as i64);
    assert!(repo.create("lama0@corp.id", "N", "h").await.is_ok(), "alamatnya bisa didaftarkan lagi");
}

async fn taking_over_an_unverified_address(pool: Pool) {
    let (repo, store) = (IrisUserRepository { pool: pool.clone() }, IrisTokenStore { pool: pool.clone() });
    let me = repo.create_with_identity("a@corp.id", "A", "iss", "s").await.unwrap();
    assert!(repo.reset_password(me.id, "a@corp.id", "", "h").await.unwrap());
    let holder = repo.create("New@corp.id", "X", "x").await.unwrap();
    let exp = Timestamp::now() + SignedDuration::from_hours(24);
    store.store(holder.id, "f", exp, "t", exp).await.unwrap();

    assert!(!repo.change_email(me.id, "a@corp.id", "bukan", "new@corp.id").await.unwrap());
    assert!(repo.find_by_id(holder.id).await.unwrap().is_some(), "dibatalkan bersama penggantiannya");
    assert_eq!(count_event(&pool, "user.delete").await, 0);

    assert!(repo.change_email(me.id, "a@corp.id", "h", "new@corp.id").await.unwrap());
    assert!(repo.find_by_id(holder.id).await.unwrap().is_none());
    assert!(!store.is_family_active("f", holder.id).await.unwrap());
    assert_eq!(count_event(&pool, "user.delete").await, 1);
    assert_eq!(count_event(&pool, "user.change_email").await, 1);
}

macro_rules! on_both {
    ($($check:ident),*) => {$(
        mod $check {
            use super::*;

            #[sqlx::test(migrations = "./migrations_postgres")]
            async fn postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
                let pg = opts.connect_with(conn.options([("search_path", "application, public")])).await.unwrap();
                super::$check(Pool::Postgres(pg)).await;
            }

            #[sqlx::test(migrations = false)]
            async fn sqlite(pool: SqlitePool) {
                crate::sqlite_migrator().run(&pool).await.unwrap();
                super::$check(Pool::SQLite(pool)).await;
            }
        }
    )*};
}

on_both!(purging_unverified_accounts, taking_over_an_unverified_address);
