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
