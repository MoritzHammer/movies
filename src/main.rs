mod catchup;
mod corrections;
mod diary;
mod discover;
mod export;
mod favorites;
mod friends;
mod groups;
mod import;
mod iptv;
mod jellyfin;
mod jellyseerr;
mod letterboxd;
mod news;
mod ntfy;
mod omdb;
mod own;
mod people;
mod position;
mod poster_tones;
mod posters;
mod priority;
mod rounds;
mod sagas;
mod search;
mod shares;
mod streaming;
#[cfg(test)]
mod testing;
mod tierlist;
mod titles;
mod tmdb;
mod together;
mod top_ten;
mod upcoming;
mod watchlist;
mod year_list;

use std::sync::Arc;

use bauhaus_kit::{account_routes, app_with_ext, serve, server::init_logging, Ext, Kit, KitConfig, Legal};
use sqlx::migrate::Migrator;

use iptv::Xtream;
use jellyfin::Accounts;
use jellyseerr::Jellyseerr;
use letterboxd::Letterboxd;
use ntfy::Ntfy;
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
    pub jellyfin: Option<Arc<Accounts>>,
    pub letterboxd: Arc<Letterboxd>,
    pub omdb: Option<Arc<Omdb>>,
    pub ntfy: Option<Arc<Ntfy>>,
    pub iptv: Option<Arc<Xtream>>,
}

/// Die Dienste, mit denen die App spricht. Alle außer TMDB und Letterboxd sind freiwillig.
struct Services {
    tmdb: Tmdb,
    jellyseerr: Option<Jellyseerr>,
    jellyfin: Option<Accounts>,
    letterboxd: Letterboxd,
    omdb: Option<Omdb>,
    ntfy: Option<Ntfy>,
    iptv: Option<Xtream>,
}

impl Services {
    fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            tmdb: Tmdb::from_env()?,
            jellyseerr: Jellyseerr::from_env(),
            jellyfin: Accounts::from_env()?,
            letterboxd: Letterboxd::from_env()?,
            omdb: Omdb::from_env()?,
            ntfy: Ntfy::from_env()?,
            iptv: Xtream::from_env()?,
        })
    }
}

async fn build(mut config: KitConfig, services: Services) -> anyhow::Result<(Movies, axum::Router)> {
    config.img_sources.push(tmdb::IMAGE_HOST);
    let movies = Movies {
        kit: Kit::init(config, &MIGRATIONS).await?,
        tmdb: Arc::new(services.tmdb),
        imports: import::Imports::default(),
        jellyseerr: services.jellyseerr,
        jellyfin: services.jellyfin.map(Arc::new),
        letterboxd: Arc::new(services.letterboxd),
        omdb: services.omdb.map(Arc::new),
        ntfy: services.ntfy.map(Arc::new),
        iptv: services.iptv.map(Arc::new),
    };
    let shares = shares::shares(&movies);
    let legal = Legal::new(&movies.kit, include_str!("legal.json"))?;
    let api = diary::routes(movies.clone())
        .merge(own::routes(movies.clone()))
        .merge(catchup::routes(movies.clone()))
        .merge(corrections::routes(movies.clone()))
        .merge(discover::routes(movies.clone()))
        .merge(export::routes(movies.clone()))
        .merge(favorites::routes(movies.clone()))
        .merge(friends::routes(movies.clone()))
        .merge(groups::routes(movies.clone()))
        .merge(import::routes(movies.clone()))
        .merge(iptv::routes(movies.clone()))
        .merge(jellyfin::routes(movies.clone()))
        .merge(legal.routes())
        .merge(letterboxd::routes(movies.clone()))
        .merge(news::routes(movies.clone()))
        .merge(omdb::routes(movies.clone()))
        .merge(people::routes(movies.clone()))
        .merge(posters::routes(movies.clone()))
        .merge(rounds::routes(movies.clone()))
        .merge(search::routes(movies.clone()))
        .merge(shares::routes(movies.clone()))
        .merge(shares.routes())
        .merge(streaming::routes(movies.clone()))
        .merge(tierlist::routes(movies.clone()))
        .merge(titles::routes(movies.clone()))
        .merge(together::routes(movies.clone()))
        .merge(top_ten::routes(movies.clone()))
        .merge(upcoming::routes(movies.clone()))
        .merge(watchlist::routes(movies.clone()))
        .merge(position::routes(movies.clone()))
        .merge(priority::routes(movies.clone()))
        .merge(year_list::routes(movies.clone()))
        .merge(account_routes(movies.kit.clone(), env!("CARGO_PKG_VERSION")));
    // Ohne Anmeldung erreichbar sind nur Impressum und Datenschutz, dazu mit Link die geteilten Regale und „Film finden“ für einen Gast.
    let ext = Ext::new(movies.kit.clone()).open(legal.links()).open(shares.links()).open(rounds::links(movies.clone()));
    let router = app_with_ext::<Web>(&movies.kit, api, ext);
    Ok((movies, router))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_logging();
    let (movies, router) = build(KitConfig::from_env("movies")?, Services::from_env()?).await?;
    tokio::spawn(titles::refresh_daily(movies.clone()));
    tokio::spawn(streaming::refresh_daily(movies.clone()));
    tokio::spawn(iptv::refresh_daily(movies.clone()));
    tokio::spawn(upcoming::notify_daily(movies.clone()));
    tokio::spawn(letterboxd::sync_hourly(movies.clone()));
    serve(&movies.kit, router).await
}
