use argus::errors::error::ArgusErr;
use iris::core::enums::Backend;

#[tokio::main]
async fn main() -> Result<(), ArgusErr> {
    dotenvy::dotenv().ok();
    let backend: Backend = std::env::var("database_backend")
        .map_err(|e| ArgusErr::operation("Failed to load backend.", e))?
        .parse()?;
    let iris = iris::Iris::connect(backend).await?;
    iris.run_migrations().await?;

    argus::log_info!("Migration done.");
    print!("Migration done.");
    Ok(())
}
