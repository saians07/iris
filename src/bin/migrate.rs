use argus::errors::error::ArgusErr;
use iris::core::enums::Backend;

#[tokio::main]
async fn main() -> Result<(), ArgusErr> {
    dotenvy::dotenv().ok();
    let backend: Backend = std::env::var("database_backend")
        .map_err(|e| ArgusErr::operation("Failed to load backend.", e))?
        .parse()?;
    match backend {
        Backend::Postgres => {
            let post = iris::Iris::connect(Backend::Postgres).await?;
            post.run_migrations().await?;

            argus::log_info!("Migration done.");
            print!("Migration done.");
            Ok(())
        }
        Backend::SQLite => {
            unimplemented!()
        }
    }
}
