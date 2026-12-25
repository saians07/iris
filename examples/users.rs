//! Contoh penggunaan iris untuk operasi user.
//!
//! Pastikan .env sudah berisi variabel koneksi, lalu jalankan:
//!
//!   cargo run --example users

use argus::{errors::error::ArgusErr, logs::log::start_tracing};
use iris::{
    Iris,
    core::enums::Backend,
    domain::{
        dtos::users::{CreateUser, UpdateUser},
        entities::users::Users,
    },
};

#[tokio::main]
async fn main() -> Result<(), ArgusErr> {
    start_tracing("iris=info");

    // Koneksi ke database
    let iris = Iris::connect(Backend::Postgres).await?;

    // Jalankan migrasi (aman dijalankan berulang — hanya menerapkan yang belum ada)
    iris.run_migrations().await?;

    let users: Users = iris.users().await;

    // --- Create ---
    let new_user = users
        .create(
            CreateUser {
                email: "budi@example.com".to_string(),
                fullname: "Budi Santoso".to_string(),
                password_hash: "$argon2id$...".to_string(), // hash dari password asli
            },
            Some(1),
        )
        .await?;

    argus::log_info!("User dibuat: {} (id={})", new_user.fullname, new_user.id);

    // --- Find by ID ---
    if let Some(user) = users.find_by_id(new_user.id).await? {
        argus::log_info!("Ditemukan: {} <{}>", user.fullname, user.email);
    }

    // --- Find by email ---
    if let Some(user) = users.find_by_email("budi@example.com").await? {
        argus::log_info!("Ditemukan via email: id={}", user.id);
    }

    // --- Update ---
    let updated = users
        .update(
            new_user.id,
            UpdateUser {
                fullname: Some("Budi Santoso Wijaya".to_string()),
                is_active: None,
            },
            Some(1),
        )
        .await?;

    argus::log_info!("Nama diperbarui: {}", updated.fullname);

    // --- Soft delete ---
    let deleted = users.delete(new_user.id, Some(1)).await?;
    argus::log_info!("User dihapus: id={}", deleted.id);

    Ok(())
}
