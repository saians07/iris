//! Waktu di batas database.
//!
//! `sea-query` belum mendukung jiff 1.x, dan binder jiff-nya panic di Postgres. Karena itu waktu
//! dikirim sebagai `time::OffsetDateTime` di dalam query, lalu untuk SQLite diubah ke teks dengan
//! panjang tetap. Pembacaan memakai `jiff_sqlx::Timestamp` di struct `FromRow`.

use jiff::Timestamp;
use sea_query::Value;
use sea_query_sqlx::SqlxValues;

/// Pembungkus agar `jiff::Timestamp` bisa dipakai sebagai nilai di query.
#[derive(Clone, Copy)]
pub(crate) struct DbTime(pub(crate) Timestamp);

impl DbTime {
    pub(crate) fn now() -> Self {
        Self(Timestamp::now())
    }
}

impl From<DbTime> for Value {
    fn from(t: DbTime) -> Self {
        // Rentang jiff (tahun -9999..=9999) sama dengan rentang `time`, jadi konversinya tidak bisa gagal.
        time::OffsetDateTime::from_unix_timestamp_nanos(t.0.as_nanosecond())
            .expect("rentang jiff::Timestamp muat di OffsetDateTime")
            .into()
    }
}

/// SQLite menyimpan waktu sebagai TEXT dan membandingkannya per karakter, jadi panjang pecahan
/// detiknya harus selalu sama: `05.12Z` dianggap LEBIH BESAR dari `05.123Z`.
pub(crate) fn sqlite_values(values: SqlxValues) -> SqlxValues {
    let fixed = values.0.into_iter().map(|v| match v {
        Value::TimeDateTimeWithTimeZone(t) => Value::String(t.map(|t| {
            let ts = Timestamp::from_nanosecond(t.unix_timestamp_nanos())
                .expect("nilai berasal dari jiff::Timestamp");
            format!("{ts:.9}")
        })),
        other => other,
    });
    SqlxValues(sea_query::Values(fixed.collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sqlite_text(ts: Timestamp) -> String {
        match sqlite_values(SqlxValues(sea_query::Values(vec![DbTime(ts).into()]))).0.0.remove(0) {
            Value::String(Some(s)) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn sqlite_text_sorts_chronologically() {
        let base = 1_798_267_845_000_000_000i128;
        let offsets = [0, 1, 100_000_000, 120_000_000, 123_000_000, 123_456_789, 999_999_999, 1_000_000_000];
        let texts: Vec<_> = offsets
            .iter()
            .map(|o| sqlite_text(Timestamp::from_nanosecond(base + o).unwrap()))
            .collect();
        assert!(texts.is_sorted_by(|a, b| a < b), "{texts:?}");
        assert!(texts.iter().all(|t| t.len() == "2026-12-26T00:00:00.000000000Z".len()));
    }

    #[test]
    fn extreme_timestamps_do_not_panic() {
        for ts in [Timestamp::MIN, Timestamp::MAX, Timestamp::UNIX_EPOCH] {
            assert!(!sqlite_text(ts).is_empty());
        }
    }
}
