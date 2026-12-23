mod entries;

use bauhaus_kit::{app, serve, server::init_logging, Kit, KitConfig};
use sqlx::migrate::Migrator;

#[derive(rust_embed::RustEmbed)]
#[folder = "web/"]
struct Web;

static MIGRATIONS: Migrator = sqlx::migrate!();

async fn build(config: KitConfig) -> anyhow::Result<(Kit, axum::Router)> {
    let kit = Kit::init(config, &MIGRATIONS).await?;
    let router = app::<Web>(&kit, entries::routes(kit.clone()));
    Ok((kit, router))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_logging();
    let (kit, router) = build(KitConfig::from_env("movies")?).await?;
    serve(&kit, router).await
}
