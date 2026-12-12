use std::str::FromStr;

use argus::errors::error::ArgusErr;

#[derive(Debug, Clone)]
pub enum Backend {
    Postgres,
    SQLite,
}

impl FromStr for Backend {
    type Err = ArgusErr;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "Postgres" => Ok(Backend::Postgres),
            "SQLite" => Ok(Backend::SQLite),
            _ => Err(ArgusErr::operation_ori(
                "This backend is not supported yet!",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_parses_postgres() {
        assert!(matches!(Backend::from_str("Postgres").unwrap(), Backend::Postgres));
    }

    #[test]
    fn backend_parses_sqlite() {
        assert!(matches!(Backend::from_str("SQLite").unwrap(), Backend::SQLite));
    }

    #[test]
    fn backend_rejects_unknown_string() {
        assert!(Backend::from_str("mysql").is_err());
    }

    #[test]
    fn backend_parsing_is_case_sensitive() {
        assert!(Backend::from_str("postgres").is_err());
        assert!(Backend::from_str("sqlite").is_err());
        assert!(Backend::from_str("POSTGRES").is_err());
    }

    #[test]
    fn backend_rejects_empty_string() {
        assert!(Backend::from_str("").is_err());
    }
}
