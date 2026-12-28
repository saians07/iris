//! Uji konkurensi: pencabutan (logout / revoke_all / reuse) yang berpacu dengan refresh().
//! "Survivor" = iterasi di mana sesi masih bisa dipakai sesudah kedua operasi selesai.

use std::sync::{Arc, OnceLock};
use std::time::Duration as StdDuration;

use argus::{
    auth::{
        ArgusAuth, AuthConfig, JwtAlgorithm, JwtConfig, PasswordPolicy, RateLimits, StoredToken, TokenStore,
    },
    errors::error::ArgusErr,
};
use jiff::{SignedDuration, Timestamp};
use rsa::{
    RsaPrivateKey, RsaPublicKey,
    pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding},
};
use sha2::{Digest, Sha256};
use sqlx::{
    SqlitePool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use crate::{
    auth::{IrisRateLimiter, IrisTokenStore, IrisUserRepository},
    core::database::Pool,
    domain::{dtos::users::CreateUser, entities::users::Users},
};

const N: usize = 100;

fn keys() -> &'static (String, String) {
    static K: OnceLock<(String, String)> = OnceLock::new();
    K.get_or_init(|| {
        let private = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap();
        let public = RsaPublicKey::from(&private);
        (
            private.to_pkcs8_pem(LineEnding::LF).unwrap().to_string(),
            public.to_public_key_pem(LineEnding::LF).unwrap(),
        )
    })
}

/// Meniru Argus lama yang tidak memeriksa tombstone family setelah `store()`:
/// `consume` pada Iris harus tetap menutup celahnya sendiri.
struct Blind(IrisTokenStore);

#[async_trait::async_trait]
impl TokenStore for Blind {
    async fn store(&self, u: i64, f: &str, fe: Timestamp, t: &str, e: Timestamp) -> Result<(), ArgusErr> {
        self.0.store(u, f, fe, t, e).await
    }
    async fn find(&self, t: &str) -> Result<Option<StoredToken>, ArgusErr> {
        self.0.find(t).await
    }
    async fn consume(&self, t: &str) -> Result<Option<StoredToken>, ArgusErr> {
        self.0.consume(t).await
    }
    async fn revoke_family(&self, f: &str) -> Result<(), ArgusErr> {
        self.0.revoke_family(f).await
    }
    async fn revoke_all_for_user(&self, u: i64) -> Result<(), ArgusErr> {
        self.0.revoke_all_for_user(u).await
    }
    async fn is_family_active(&self, f: &str, user_id: i64) -> Result<bool, ArgusErr> {
        self.0.is_family_active(f, user_id).await
    }
    async fn is_family_revoked(&self, _: &str) -> Result<bool, ArgusErr> {
        Ok(false)
    }
}

const MFA_KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

type Auth<S> = ArgusAuth<IrisUserRepository, S>;

pub(crate) async fn build_auth<S: TokenStore>(pool: &Pool, tokens: S) -> Auth<S> {
    let (private, public) = keys();
    let cfg = AuthConfig {
        jwt: JwtConfig {
            algorithm: JwtAlgorithm::RS256,
            previous_keys: vec![],
            private_key_pem: private.clone(),
            public_key_pem: public.clone(),
            access_token_ttl: StdDuration::from_secs(900),
            refresh_token_ttl: StdDuration::from_secs(7 * 86400),
            session_max_lifetime: StdDuration::from_secs(30 * 86400),
            audience: "race".into(),
            issuer: "race".into(),
            internal_key: MFA_KEY.into(),
        },
        oidc: None,
        mfa: Some(argus::auth::MfaConfig::new(Arc::new(crate::auth::IrisMfaStore { pool: pool.clone() }), "Iris Test", MFA_KEY).unwrap()),
        password: PasswordPolicy::default(),
        rate_limits: {
            // limiter asli lewat DB; cooldown email dimatikan agar tes bisa meminta berulang
            let mut l = RateLimits::new(Arc::new(IrisRateLimiter { pool: pool.clone() }));
            l.email_verification_max = u32::MAX;
            l.email.max = u32::MAX;
            l.email_daily.max = u32::MAX;
            l
        },
        max_concurrent_password_ops: 4,
        max_public_password_ops_per_minute: u32::MAX,
        sso_only: false,
        on_alert: None,
        require_verified_email: false,
        email_verification_ttl: StdDuration::from_secs(600),
    };
    ArgusAuth::new(
        cfg,
        IrisUserRepository { pool: pool.clone() },
        tokens,
    )
    .await
    .unwrap()
}

/// Sama dengan hash di Argus: token dan audience dari `build_auth`.
fn sha(raw: &str) -> String {
    format!("{:x}", Sha256::digest(format!("{raw}\nrace")))
}

async fn all_hashes(pool: &Pool, uid: i64) -> Vec<String> {
    match pool {
        Pool::Postgres(p) => sqlx::query_scalar("SELECT token FROM refresh_tokens WHERE user_id = $1")
            .bind(uid)
            .fetch_all(p)
            .await
            .unwrap(),
        Pool::SQLite(p) => sqlx::query_scalar("SELECT token FROM refresh_tokens WHERE user_id = ?")
            .bind(uid)
            .fetch_all(p)
            .await
            .unwrap(),
    }
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Scenario {
    Reuse,
    Logout,
    RevokeAll,
}

/// Mengembalikan jumlah iterasi yang menyisakan sesi hidup.
async fn run<S: TokenStore + 'static>(pool: &Pool, auth: &Arc<Auth<S>>, sc: Scenario, tag: &str) -> usize {
    let round = format!("{tag}-{}", sc as u8);
    let mut survivors = 0;
    for i in 0..N {
        let uid = Users { pool }
            .create(
                CreateUser {
                    email: format!("u{round}-{i}@race.test"),
                    fullname: "R".into(),
                    password_hash: "x".into(),
                },
                None,
            )
            .await
            .unwrap()
            .id;
        let raw = format!("raw-{round}-{i}-{}", "t".repeat(40));
        let now = Timestamp::now();
        let store = IrisTokenStore { pool: pool.clone() };
        argus::auth::TokenStore::store(
            &store,
            uid,
            &format!("fam-{round}-{i}"),
            now + SignedDuration::from_hours(30 * 24),
            &sha(&raw),
            now + SignedDuration::from_hours(7 * 24),
        )
        .await
        .unwrap();

        let (a1, a2) = (auth.clone(), auth.clone());
        let r1 = raw.clone();
        let t1 = tokio::spawn(async move { a1.refresh(&r1).await });
        let r2 = raw.clone();
        // jitter awal menyapu berbagai interleaving; kode yang diuji tidak disentuh
        let jitter = StdDuration::from_micros((i as u64 % 12) * 250);
        let t2 = tokio::spawn(async move {
            tokio::time::sleep(jitter).await;
            match sc {
                Scenario::Reuse => a2.refresh(&r2).await.map(Some),
                Scenario::Logout => a2.logout(&r2).await.map(|_| None),
                Scenario::RevokeAll => a2.revoke_all_sessions(uid).await.map(|_| None),
            }
        });
        let (o1, o2) = (t1.await.unwrap(), t2.await.unwrap());

        let mut handed_out: Vec<String> = vec![];
        for o in [o1.ok(), o2.ok().flatten()].into_iter().flatten() {
            handed_out.push(o.refresh_token);
        }

        let mut alive = false;
        for h in &handed_out {
            alive |= auth.refresh(h).await.is_ok();
        }
        let store = IrisTokenStore { pool: pool.clone() };
        for h in all_hashes(pool, uid).await {
            alive |= argus::auth::TokenStore::consume(&store, &h).await.unwrap().is_some();
        }
        survivors += alive as usize;
    }
    survivors
}

async fn stress<S: TokenStore + 'static>(pool: Pool, label: &str, tokens: S) {
    let auth = Arc::new(build_auth(&pool, tokens).await);
    let reuse = run(&pool, &auth, Scenario::Reuse, label).await;
    let logout = run(&pool, &auth, Scenario::Logout, label).await;
    let revoke_all = run(&pool, &auth, Scenario::RevokeAll, label).await;
    println!("RACE[{label}] survivors/{N}: reuse={reuse} logout={logout} revoke_all={revoke_all}");
    assert_eq!(reuse + logout + revoke_all, 0, "sesi selamat dari pencabutan ({label})");
}

async fn both(pool: Pool, backend: &str) {
    stress(pool.clone(), &format!("{backend}/argus-saat-ini"), IrisTokenStore { pool: pool.clone() }).await;
    stress(pool.clone(), &format!("{backend}/tanpa-cek-tombstone"), Blind(IrisTokenStore { pool })).await;
}

#[sqlx::test(migrations = "./migrations_postgres")]
async fn race_postgres(opts: PgPoolOptions, conn: PgConnectOptions) {
    let pg = opts
        .max_connections(8)
        .connect_with(conn.options([("search_path", "application, public")]))
        .await
        .unwrap();
    both(Pool::Postgres(pg), "postgres").await;
}

#[sqlx::test(migrations = false)]
async fn race_sqlite(pool: SqlitePool) {
    crate::sqlite_migrator().run(&pool).await.unwrap();
    both(Pool::SQLite(pool), "sqlite").await;
}
