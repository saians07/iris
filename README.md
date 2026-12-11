# IRIS

![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)

A private database communication layer written in Rust. Supports PostgreSQL and SQLite.

## Overview

IRIS is a Rust library that provides a typed, async database interface built on `sqlx` and `sea-query`. It handles environment-based configuration, connection pooling, database migrations, and query building — all without needing a live database at compile time.

## Features

- PostgreSQL and SQLite backends via a single `Iris` entry point
- Environment-variable-driven configuration (no hardcoded credentials)
- Built-in migration runner
- Type-safe query building via `sea-query` (no `DATABASE_URL` required at compile time)
- Structured error handling via [`argus`](https://github.com/saians07/argus)
- Tracing support via `argus` logging macros

## Requirements

- Rust 2024 edition
- A running PostgreSQL or SQLite instance
- Environment variables set (see below)

## Environment Variables

Create a `.env` file at the project root.

**PostgreSQL:**

| Variable            | Description                            |
|---------------------|----------------------------------------|
| `database_username` | Database username                      |
| `database_password` | Database password                      |
| `database_name`     | Target database name                   |
| `database_host`     | Database host (e.g. `localhost`)       |
| `database_port`     | Database port (e.g. `5432`)            |
| `database_backend`  | Set to `Postgres`                      |

**SQLite:**

| Variable           | Description                             |
|--------------------|-----------------------------------------|
| `sqlite_path`      | Path to the `.db` file                  |
| `database_backend` | Set to `SQLite`                         |

## Tracing

IRIS uses [`argus`](https://github.com/saians07/argus) for structured logging. Initialize the tracer at the start of your binary:

```rust
use argus::logs::log;

fn main() {
    log::start_tracing("iris=info");
    // or for more detail:
    // log::start_tracing("iris=debug");
}
```

The directive string is a per-crate level filter — `iris=info` captures informational logs from this crate, `iris=debug` includes debug-level output as well.

Available logging macros from `argus`:

| Macro                   | Description                         |
|-------------------------|-------------------------------------|
| `log_info!`             | Informational message               |
| `log_warn!`             | Warning message                     |
| `log_debug!`            | Debug message                       |
| `log_error!`            | Error message                       |
| `log_info_with_ids!`    | Info with a request ID prefix       |
| `log_warning_with_ids!` | Warning with a request ID prefix    |
| `log_debug_with_ids!`   | Debug with a request ID prefix      |
| `log_error_with_ids!`   | Error with a request ID prefix      |

The `*_with_ids!` variants take a request ID as the first argument and prefix the log line with its first 8 characters.

## Running Migrations

```bash
cargo run --bin migrate
```

Reads `database_backend` from the environment, connects to the configured database, and runs all pending migrations from `./migrations`. Safe to run repeatedly — only unapplied migrations are executed.

## Schema

The `application` schema contains:

```sql
CREATE TABLE application.users (
    id               BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email            TEXT        NOT NULL,
    fullname         TEXT        NOT NULL,
    password_hash    TEXT        NOT NULL,
    is_active        BOOLEAN     NOT NULL DEFAULT true,
    email_verified_at TIMESTAMPTZ,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at       TIMESTAMPTZ
);

CREATE TABLE application.roles (
    id   BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);

CREATE TABLE application.permissions (
    id     BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    action TEXT NOT NULL UNIQUE
);

CREATE TABLE application.role_permissions (
    role_id       BIGINT REFERENCES application.roles(id) ON DELETE CASCADE,
    permission_id BIGINT REFERENCES application.permissions(id) ON DELETE CASCADE,
    PRIMARY KEY (role_id, permission_id)
);

CREATE TABLE application.user_roles (
    user_id BIGINT REFERENCES application.users(id) ON DELETE CASCADE,
    role_id BIGINT REFERENCES application.roles(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, role_id)
);
```

Email uniqueness is enforced case-insensitively. User deletion is a soft delete via `deleted_at`.

## Usage

### Connect & Migrate

```rust
use argus::logs;
use iris::{Iris, core::enums::Backend};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    logs::start_tracing("iris=info");

    let iris = Iris::connect(Backend::Postgres).await?;
    iris.run_migrations().await?;

    Ok(())
}
```

### Users

```rust
use iris::{
    Iris,
    core::enums::Backend,
    domain::dtos::users::{CreateUser, UpdateUser},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let iris = Iris::connect(Backend::Postgres).await?;
    let users = iris.users().await;

    // Create
    let user = users.create(CreateUser {
        email: "budi@example.com".to_string(),
        fullname: "Budi Santoso".to_string(),
        password_hash: "$argon2id$...".to_string(),
    }).await?;

    // Find by ID
    if let Some(u) = users.find_by_id(user.id).await? {
        println!("{} <{}>", u.fullname, u.email);
    }

    // Find by email
    if let Some(u) = users.find_by_email("budi@example.com").await? {
        println!("Active: {}", u.is_active);
    }

    // Update
    users.update(user.id, UpdateUser {
        fullname: Some("Budi Santoso Wijaya".to_string()),
        is_active: None,
    }).await?;

    // Soft delete
    users.delete(user.id).await?;

    Ok(())
}
```

A runnable version of this example is available at [`examples/users.rs`](examples/users.rs):

```bash
cargo run --example users
```

## Dependencies

| Crate           | Purpose                                        |
|-----------------|------------------------------------------------|
| `sqlx`          | Async database driver & migrations             |
| `sea-query`     | Type-safe SQL query builder (Postgres & SQLite)|
| `sea-query-sqlx`| Bridge between sea-query and sqlx              |
| `tokio`         | Async runtime                                  |
| `dotenvy`       | `.env` file loading                            |
| `chrono`        | Timestamp handling                             |
| `uuid`          | UUID support                                   |
| `argus`         | Structured logging & error types               |

## License

This project is licensed under the [MIT License](LICENSE).
