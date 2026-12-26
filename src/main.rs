mod diary;
mod export;
mod favorites;
mod import;
mod jellyfin;
mod jellyseerr;
mod letterboxd;
mod news;
mod omdb;
mod posters;
mod search;
mod streaming;
#[cfg(test)]
mod testing;
mod titles;
mod tmdb;
mod watchlist;

use std::sync::Arc;

use bauhaus_kit::{app, serve, server::init_logging, Kit, KitConfig};
use sqlx::migrate::Migrator;

use jellyfin::Jellyfin;
use jellyseerr::Jellyseerr;
use letterboxd::Letterboxd;
use omdb::Omdb;
use tmdb::Tmdb;

#[derive(rust_embed::RustEmbed)]
#[folder = "web/"]
struct Web;

static MIGRATIONS: Migrator = sqlx::migrate!();

#[derive(Clone)]
pub struct Movies {
    pub kit: Kit,
    pub tmdb: Arc<Tmdb>,
    pub imports: import::Imports,
    pub jellyseerr: Option<Jellyseerr>,
    pub jellyfin: Option<Arc<Jellyfin>>,
    pub letterboxd: Arc<Letterboxd>,
    pub omdb: Option<Arc<Omdb>>,
}

async fn build(mut config: KitConfig, tmdb: Tmdb, jellyseerr: Option<Jellyseerr>, jellyfin: Option<Jellyfin>, letterboxd: Letterboxd, omdb: Option<Omdb>) -> anyhow::Result<(Movies, axum::Router)> {
    config.img_sources.push(tmdb::IMAGE_HOST);
    let movies = Movies {
        kit: Kit::init(config, &MIGRATIONS).await?,
        tmdb: Arc::new(tmdb),
        imports: import::Imports::default(),
        jellyseerr,
        jellyfin: jellyfin.map(Arc::new),
        letterboxd: Arc::new(letterboxd),
        omdb: omdb.map(Arc::new),
    };
    let api = diary::routes(movies.clone())
        .merge(export::routes(movies.clone()))
        .merge(favorites::routes(movies.clone()))
        .merge(import::routes(movies.clone()))
        .merge(letterboxd::routes(movies.clone()))
        .merge(news::routes(movies.clone()))
        .merge(omdb::routes(movies.clone()))
        .merge(posters::routes(movies.clone()))
        .merge(search::routes(movies.clone()))
        .merge(streaming::routes(movies.clone()))
        .merge(titles::routes(movies.clone()))
        .merge(watchlist::routes(movies.clone()));
    let router = app::<Web>(&movies.kit, api);
    Ok((movies, router))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_logging();
    let (movies, router) = build(KitConfig::from_env("movies")?, Tmdb::from_env()?, Jellyseerr::from_env(), Jellyfin::from_env()?, Letterboxd::from_env()?, Omdb::from_env()?).await?;
    tokio::spawn(titles::refresh_daily(movies.clone()));
    tokio::spawn(streaming::refresh_daily(movies.clone()));
    tokio::spawn(letterboxd::sync_hourly(movies.clone()));
    serve(&movies.kit, router).await
}
