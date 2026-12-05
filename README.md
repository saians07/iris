# IRIS

![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)

A private database communication layer written in Rust. Currently supports PostgreSQL only.

## Overview

IRIS is a Rust library that provides a typed, async connection pool to a private PostgreSQL database. It handles environment-based configuration, connection pooling via `sqlx`, and database migrations out of the box.

## Features

- PostgreSQL connection pool using `sqlx` with `rustls`
- Environment-variable-driven configuration (no hardcoded credentials)
- Built-in migration runner
- Structured error handling via [`argus`](https://github.com/saians07/argus)
- Tracing support via `argus` logging macros

## Requirements

- Rust 2024 edition
- A running PostgreSQL instance
- Environment variables set (see below)

## Environment Variables

Export the following environment keys:

| Variable            | Description                          |
|---------------------|--------------------------------------|
| `database_username` | Database username                  |
| `database_password` | Database password                  |
| `database_name`     | Target database name                 |
| `database_host`     | Database host (e.g. `localhost`)     |
| `database_port`     | Database port (e.g. `5432`)          |
| `database_backend`  | Backend type — currently: `Postgres` |

## Tracing

IRIS uses [`argus`](https://github.com/saians07/argus) for structured logging. Initialize the tracer at the start of your binary by calling `start_tracing` with a filter directive:

```rust
use argus::logs;

fn main() {
    logs::start_tracing("iris=info");
    // or for more detail:
    // logs::start_tracing("iris=debug");
}
```

The directive string is a per-crate level filter — `iris=info` captures informational logs from this crate, `iris=debug` includes debug-level output as well.

Available logging macros from `argus`:

| Macro                    | Description                                |
|--------------------------|--------------------------------------------|
| `log_info!`              | Informational message                      |
| `log_warn!`              | Warning message                            |
| `log_debug!`             | Debug message                              |
| `log_error!`             | Error message                              |
| `log_info_with_ids!`     | Info with a request ID prefix              |
| `log_warning_with_ids!`  | Warning with a request ID prefix           |
| `log_debug_with_ids!`    | Debug with a request ID prefix             |
| `log_error_with_ids!`    | Error with a request ID prefix             |

The `*_with_ids!` variants take a request ID as the first argument and prefix the log line with its first 8 characters.

## Running Migrations

```bash
cargo run --bin migrate
```

This reads `database_backend` from the environment, connects to the configured database, and runs all pending migrations from `./migrations`.

## Schema

The initial migration creates the `application` schema with a `users` table:

```sql
CREATE TABLE application.users (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    email      TEXT        NOT NULL,
    fullname   TEXT        NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

Email uniqueness is enforced case-insensitively via a unique index on `lower(email)`.

## Usage as a Library

```rust
use iris::{connect_postgres, run_migrations_postgres};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = connect_postgres().await?;
    run_migrations_postgres(&pool).await?;
    Ok(())
}
```

## Dependencies

| Crate     | Purpose                              |
|-----------|--------------------------------------|
| `sqlx`    | Async PostgreSQL driver & migrations |
| `tokio`   | Async runtime                        |
| `dotenvy` | `.env` file loading                  |
| `secrecy` | Credential safety                    |
| `uuid`    | UUID generation                      |
| `chrono`  | Timestamp handling                   |
| `argus`   | Structured logging & error types     |

## License

This project is licensed under the [MIT License](LICENSE).
