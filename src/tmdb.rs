//! Einziger Weg zur TMDB-API. Der Schlüssel bleibt hier: Er steht weder in Antworten noch im Log.

mod credits;
mod dates;
mod discover;
mod offers;
mod sagas;

use std::time::Duration;

use bauhaus_kit::{config::var, AppError, AppResult};
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use credits::{people, Credits, RawPerson};
pub use credits::Person;
use dates::{dates, Releases};
pub use discover::Bar;
pub use offers::{plain_name, Provider, Providers};
pub use sagas::Saga;

/// Plakate lädt der Browser direkt von dort.
pub const IMAGE_HOST: &str = "https://image.tmdb.org";
const API: &str = "https://api.themoviedb.org/3";
const MAX_TRIES: u64 = 4;
const MAX_POSTERS: usize = 60;
const GERMAN: (&str, &str) = ("language", "de-DE");

pub struct Tmdb {
    http: Client,
    base: String,
    images: String,
    key: Option<String>,
}

/// TMDB zählt Filme und Serien getrennt: Erst Art und Nummer zusammen sind eindeutig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum Kind {
    Film,
    Serie,
}

impl Kind {
    /// So heißt die Art in Adressen bei TMDB und Jellyseerr.
    pub fn path(self) -> &'static str {
        match self {
            Self::Film => "movie",
            Self::Serie => "tv",
        }
    }
}

/// Der Pfad landet in Adressen, deshalb nur die Form, die TMDB vergibt.
pub fn is_image_path(path: &str) -> bool {
    let name = path.strip_prefix('/').and_then(|p| p.strip_suffix(".jpg").or_else(|| p.strip_suffix(".png")));
    name.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

/// Ein Film oder eine Serie, wie die App sie braucht.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Title {
    pub kind: Kind,
    pub tmdb_id: i64,
    #[serde(skip)]
    pub imdb_id: Option<String>,
    pub title: String,
    pub original_title: String,
    pub year: Option<i64>,
    pub poster: Option<String>,
    pub tmdb_rating: Option<f64>,
    pub tmdb_votes: Option<i64>,
    /// Nur in der Einzelabfrage enthalten, nicht in der Suche.
    pub seasons: Option<i64>,
    /// Minuten, bei Serien je Folge. Auch nur in der Einzelabfrage.
    pub runtime: Option<i64>,
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub about: About,
    /// Auch nur in der Einzelabfrage, ohne Specials.
    #[serde(skip)]
    #[sqlx(skip)]
    pub season_list: Vec<Season>,
    /// Starttermine von Filmen, auch nur in der Einzelabfrage: kino, digital oder start.
    #[serde(skip)]
    #[sqlx(skip)]
    pub dates: Vec<(&'static str, String)>,
    /// Regie und Besetzung, auch nur in der Einzelabfrage.
    #[serde(skip)]
    #[sqlx(skip)]
    pub people: Vec<Person>,
    /// Länder als Kürzel wie „US,GB“, auch nur in der Einzelabfrage.
    #[serde(skip)]
    #[sqlx(default)]
    pub countries: Option<String>,
    /// Nummer der Filmreihe, auch nur in der Einzelabfrage.
    #[serde(skip)]
    #[sqlx(skip)]
    pub saga: Option<i64>,
}

/// Für die Seite eines Titels. In Listen fehlen diese Angaben, nur die Watchlist nennt die Genres.
#[derive(Debug, Clone, Default, Serialize, sqlx::FromRow)]
#[sqlx(default)]
pub struct About {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genres: Option<String>,
    /// Kennung des Videos bei YouTube.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trailer: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Season {
    pub number: i64,
    /// Erster Tag der Ausstrahlung, wenn er feststeht.
    pub air_date: Option<String>,
    pub episodes: i64,
    /// Keine weitere Folge dieser Staffel ist angekündigt.
    pub complete: bool,
}

pub struct Page {
    pub titles: Vec<Title>,
    pub more: bool,
}

#[derive(Deserialize)]
struct RawPage {
    page: u32,
    total_pages: u32,
    results: Vec<Value>,
}

impl RawPage {
    fn rows(self) -> impl Iterator<Item = Raw> {
        rows(self.results)
    }
}

/// Ein Treffer in unerwarteter Form fällt weg, statt die ganze Liste scheitern zu lassen.
fn rows(list: Vec<Value>) -> impl Iterator<Item = Raw> {
    list.into_iter().filter_map(|row| Raw::deserialize(row).inspect_err(|err| tracing::warn!(error = %err, "tmdb result skipped")).ok())
}

/// Alle Filme einer Person.
#[derive(Deserialize)]
struct Filmography {
    cast: Vec<Value>,
    crew: Vec<Value>,
}

/// Antwort von TMDB. Serien nennen die gleichen Angaben anders als Filme.
#[derive(Deserialize)]
struct Raw {
    id: i64,
    #[serde(alias = "name")]
    title: String,
    #[serde(alias = "original_name")]
    original_title: Option<String>,
    #[serde(alias = "first_air_date")]
    release_date: Option<String>,
    poster_path: Option<String>,
    vote_average: Option<f64>,
    vote_count: Option<i64>,
    popularity: Option<f64>,
    number_of_seasons: Option<i64>,
    runtime: Option<i64>,
    #[serde(default)]
    episode_run_time: Vec<i64>,
    last_episode_to_air: Option<Episode>,
    next_episode_to_air: Option<Episode>,
    #[serde(default)]
    seasons: Vec<RawSeason>,
    external_ids: Option<ExternalIds>,
    backdrop_path: Option<String>,
    overview: Option<String>,
    #[serde(default)]
    genres: Vec<Genre>,
    /// Nur in Listen, dort statt der Namen.
    #[serde(default)]
    genre_ids: Vec<i64>,
    videos: Option<Videos>,
    release_dates: Option<Releases>,
    #[serde(alias = "aggregate_credits")]
    credits: Option<Credits>,
    #[serde(default)]
    created_by: Vec<RawPerson>,
    #[serde(default)]
    origin_country: Vec<String>,
    #[serde(default)]
    production_countries: Vec<Country>,
    belongs_to_collection: Option<Id>,
}

#[derive(Deserialize)]
struct Country {
    iso_3166_1: String,
}

#[derive(Deserialize)]
struct RawName {
    name: String,
    profile_path: Option<String>,
}

/// Herkunft, sonst wo produziert wurde. Das Kürzel landet in einer Liste, deshalb nur zwei Buchstaben.
fn countries(origin: Vec<String>, produced: Vec<Country>) -> Option<String> {
    let mut list = if origin.is_empty() { produced.into_iter().map(|c| c.iso_3166_1).collect() } else { origin };
    list.retain(|c| c.len() == 2 && c.chars().all(|c| c.is_ascii_uppercase()));
    (!list.is_empty()).then(|| list.join(","))
}

#[derive(Deserialize)]
struct Genre {
    name: String,
}

#[derive(Deserialize)]
struct Videos {
    results: Vec<Video>,
}

#[derive(Deserialize)]
struct Video {
    key: String,
    site: String,
    #[serde(rename = "type")]
    kind: String,
    iso_639_1: Option<String>,
    #[serde(default)]
    official: bool,
}

/// Am liebsten auf Deutsch und vom Verleih. Die Kennung landet in einer Adresse, deshalb nur die Form von YouTube.
fn trailer(videos: Vec<Video>) -> Option<String> {
    let usable = |v: &Video| {
        v.site == "YouTube" && v.kind == "Trailer" && !v.key.is_empty() && v.key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    videos.into_iter().filter(usable).min_by_key(|v| (v.iso_639_1.as_deref() != Some("de"), !v.official)).map(|v| v.key)
}

#[derive(Deserialize)]
struct Episode {
    runtime: Option<i64>,
    season_number: Option<i64>,
}

#[derive(Deserialize)]
struct RawSeason {
    season_number: i64,
    air_date: Option<String>,
    episode_count: Option<i64>,
}

#[derive(Deserialize)]
struct Found {
    movie_results: Vec<Id>,
    tv_results: Vec<Id>,
}

#[derive(Deserialize)]
struct Id {
    id: i64,
}

#[derive(Deserialize)]
struct Images {
    posters: Vec<Image>,
}

#[derive(Deserialize)]
struct Image {
    file_path: String,
}

#[derive(Deserialize)]
struct ExternalIds {
    imdb_id: Option<String>,
}

/// Nummern unter null tragen nur eigene Titel, die kennt TMDB nicht.
fn known(id: i64) -> AppResult<()> {
    if id < 0 { Err(AppError::NotFound) } else { Ok(()) }
}

/// „Obsession 2026“ wird zu „Obsession“ und „2026“.
fn split_year(query: &str) -> Option<(&str, &str)> {
    let (name, year) = query.rsplit_once(' ')?;
    let year = year.strip_prefix('(').and_then(|y| y.strip_suffix(')')).unwrap_or(year);
    let valid = year.len() == 4 && year.parse().is_ok_and(|y: u32| (1870..2100).contains(&y));
    (valid && !name.trim().is_empty()).then(|| (name.trim(), year))
}

impl Raw {
    fn into_title(self, kind: Kind) -> Title {
        let next = self.next_episode_to_air.and_then(|e| e.season_number);
        let season = |s: RawSeason| Season {
            number: s.season_number,
            air_date: s.air_date.filter(|d| !d.is_empty()),
            episodes: s.episode_count.unwrap_or(0),
            complete: next.is_none_or(|n| s.season_number < n),
        };
        let genres: Vec<String> = self.genres.into_iter().map(|g| g.name).collect();
        Title {
            about: About {
                backdrop: self.backdrop_path.filter(|p| is_image_path(p)),
                overview: self.overview.map(|o| o.trim().to_string()).filter(|o| !o.is_empty()),
                genres: (!genres.is_empty()).then(|| genres.join(", ")),
                trailer: self.videos.and_then(|v| trailer(v.results)),
            },
            dates: if kind == Kind::Film { dates(self.release_date.as_deref(), self.release_dates) } else { vec![] },
            season_list: self.seasons.into_iter().filter(|s| s.season_number > 0).map(season).collect(),
            people: people(self.credits, self.created_by),
            countries: countries(self.origin_country, self.production_countries),
            saga: self.belongs_to_collection.map(|c| c.id),
            kind,
            tmdb_id: self.id,
            imdb_id: self.external_ids.and_then(|e| e.imdb_id).filter(|id| !id.is_empty()),
            // Bei unbekanntem Datum schickt TMDB einen leeren Text oder gar nichts.
            year: self.release_date.as_deref().and_then(|d| d.get(..4)?.parse().ok()),
            original_title: self.original_title.unwrap_or_else(|| self.title.clone()),
            title: self.title,
            poster: self.poster_path,
            tmdb_rating: self.vote_average,
            tmdb_votes: Some(self.vote_count.unwrap_or(0)),
            seasons: self.number_of_seasons,
            // Bei Serien ist episode_run_time oft leer, dann zählt die letzte Folge.
            runtime: [self.runtime, self.episode_run_time.first().copied(), self.last_episode_to_air.and_then(|e| e.runtime)]
                .into_iter()
                .flatten()
                .find(|&minutes| minutes > 0),
        }
    }
}

impl Tmdb {
    /// `TMDB_API_URL` und `TMDB_IMAGE_URL` sind nur für Tests gedacht.
    pub fn from_env() -> anyhow::Result<Self> {
        let images = var("TMDB_IMAGE_URL").unwrap_or_else(|| IMAGE_HOST.into());
        Self::new(var("TMDB_API_URL").unwrap_or_else(|| API.into()), images, var("TMDB_API_KEY"))
    }

    pub fn new(base: String, images: String, key: Option<String>) -> anyhow::Result<Self> {
        let http = Client::builder().timeout(Duration::from_secs(10)).redirect(Policy::none()).build()?;
        Ok(Self { http, base, images, key })
    }

    /// Filme und Serien gemischt. Mit Jahr am Ende („Obsession 2026“) sucht TMDB das Jahr im Titel.
    /// Gibt es so nichts, gilt es als Erscheinungsjahr.
    pub async fn search(&self, query: &str, page: u32) -> AppResult<Page> {
        let found = self.search_both(query, None, page).await?;
        match split_year(query) {
            Some((name, year)) if found.titles.is_empty() => self.search_both(name, Some(year), page).await,
            _ => Ok(found),
        }
    }

    /// Zwei Abfragen statt `/search/multi`: Dort nehmen Personen und Filmreihen den Titeln die Plätze weg.
    async fn search_both(&self, name: &str, year: Option<&str>, page: u32) -> AppResult<Page> {
        let page = page.to_string();
        let query = |year_key| {
            let mut query = vec![("query", name), ("page", &page), ("include_adult", "false"), GERMAN];
            query.extend(year.map(|y| (year_key, y)));
            query
        };
        let (films, shows) = (query("year"), query("first_air_date_year"));
        let (films, shows): (RawPage, RawPage) = tokio::try_join!(self.get("/search/movie", &films), self.get("/search/tv", &shows))?;
        // TMDB liefert höchstens 500 Seiten.
        let more = [&films, &shows].iter().any(|found| found.page < found.total_pages.min(500));
        let rows = films.rows().map(|raw| (Kind::Film, raw)).chain(shows.rows().map(|raw| (Kind::Serie, raw)));
        let mut hits: Vec<(bool, f64, Title)> = rows
            .map(|(kind, raw)| {
                let popularity = raw.popularity.unwrap_or(0.0);
                let title = raw.into_title(kind);
                let exact = [&title.title, &title.original_title].iter().any(|t| t.to_lowercase() == name.to_lowercase());
                (exact, popularity, title)
            })
            .collect();
        // Wer genau so heißt, steht vorn, danach zählt die Beliebtheit.
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        Ok(Page { titles: hits.into_iter().map(|(_, _, title)| title).collect(), more })
    }

    pub async fn title(&self, kind: Kind, id: i64) -> AppResult<Title> {
        known(id)?;
        let raw: Raw = self.get(&format!("/{}/{id}", kind.path()), &[("append_to_response", if kind == Kind::Film { "external_ids,videos,release_dates,credits" } else { "external_ids,videos,aggregate_credits" }), ("include_video_language", "de,en"), GERMAN]).await?;
        Ok(raw.into_title(kind))
    }

    /// Name und Bild einer Person.
    pub async fn person(&self, id: i64) -> AppResult<(String, Option<String>)> {
        known(id)?;
        let found: RawName = self.get(&format!("/person/{id}"), &[GERMAN]).await?;
        Ok((found.name, found.profile_path.filter(|p| is_image_path(p))))
    }

    /// Filme, in denen jemand mitspielt oder Regie führt, jeder einmal und die mit den meisten Stimmen zuerst.
    pub async fn films_of(&self, id: i64) -> AppResult<Vec<Title>> {
        known(id)?;
        let mut found: Filmography = self.get(&format!("/person/{id}/movie_credits"), &[GERMAN]).await?;
        found.crew.retain(|row| row["job"] == "Director");
        found.cast.append(&mut found.crew);
        found.cast.retain(|row| row["adult"] != true);
        let mut films: Vec<Title> = rows(found.cast).map(|raw| raw.into_title(Kind::Film)).collect();
        films.sort_by_key(|film| (std::cmp::Reverse(film.tmdb_votes), film.tmdb_id));
        films.dedup_by_key(|film| film.tmdb_id);
        Ok(films)
    }

    /// Art und Nummer zu einer Kennung von IMDb.
    pub async fn find_imdb(&self, imdb_id: &str) -> AppResult<Option<(Kind, i64)>> {
        let found: Found = self.get(&format!("/find/{imdb_id}"), &[("external_source", "imdb_id")]).await?;
        let first = |list: &[Id], kind| list.first().map(|i| (kind, i.id));
        Ok(first(&found.movie_results, Kind::Film).or_else(|| first(&found.tv_results, Kind::Serie)))
    }

    /// Nur Filme und mit englischen Titeln, denn so nennt Letterboxd sie.
    pub async fn search_films(&self, name: &str, year: Option<i64>) -> AppResult<Vec<Title>> {
        let year = year.map(|y| y.to_string()).unwrap_or_default();
        let mut query = vec![("query", name), ("language", "en-US"), ("include_adult", "false")];
        if !year.is_empty() {
            query.push(("year", &year));
        }
        let found: RawPage = self.get("/search/movie", &query).await?;
        Ok(found.rows().map(|raw| raw.into_title(Kind::Film)).collect())
    }

    /// Serien mit englischen Titeln. Letterboxd führt einige Miniserien.
    pub async fn search_shows(&self, name: &str, year: Option<i64>) -> AppResult<Vec<Title>> {
        let year = year.map(|y| y.to_string()).unwrap_or_default();
        let mut query = vec![("query", name), ("language", "en-US"), ("include_adult", "false")];
        if !year.is_empty() {
            query.push(("first_air_date_year", &year));
        }
        let found: RawPage = self.get("/search/tv", &query).await?;
        Ok(found.rows().map(|raw| raw.into_title(Kind::Serie)).collect())
    }

    /// Plakate zum Auswählen: deutsche, englische und solche ohne Text, die beliebtesten zuerst.
    pub async fn posters(&self, kind: Kind, id: i64) -> AppResult<Vec<String>> {
        known(id)?;
        let found: Images = self.get(&format!("/{}/{id}/images", kind.path()), &[("include_image_language", "de,en,null")]).await?;
        Ok(found.posters.into_iter().map(|p| p.file_path).filter(|p| is_image_path(p)).take(MAX_POSTERS).collect())
    }

    /// Art und Inhalt eines Plakats.
    /// `size` nach TMDB, z. B. `w780`.
    pub async fn image(&self, size: &str, path: &str) -> AppResult<(String, Vec<u8>)> {
        if !is_image_path(path) {
            return Err(AppError::NotFound);
        }
        let failed = |err: reqwest::Error| {
            tracing::warn!(error = ?err, "tmdb image failed");
            AppError::Upstream("Das Plakat lässt sich gerade nicht laden.".into())
        };
        let resp = self.http.get(format!("{}/t/p/{size}{path}", self.images)).send().await.map_err(failed)?.error_for_status().map_err(failed)?;
        let kind = if path.ends_with(".png") { "image/png" } else { "image/jpeg" };
        Ok((kind.into(), resp.bytes().await.map_err(failed)?.to_vec()))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> AppResult<T> {
        let key = self.key.as_deref().ok_or_else(|| AppError::Upstream("Die Suche braucht noch den TMDB_API_KEY in der .env auf dem Server.".into()))?;
        let request = self.http.get(format!("{}{path}", self.base)).query(query);
        // TMDB vergibt zwei Arten: einen kurzen Schlüssel für die Adresse und ein langes Token mit Punkten.
        let request = if key.contains('.') { request.bearer_auth(key) } else { request.query(&[("api_key", key)]) };

        // without_url, weil der kurze Schlüssel in der Adresse steht.
        let unreachable = |err: reqwest::Error| {
            tracing::warn!(error = ?err.without_url(), path, "tmdb request failed");
            AppError::Upstream("TMDB ist gerade nicht erreichbar. Versuch es später noch einmal.".into())
        };
        let mut tries = 0;
        let resp = loop {
            let again = request.try_clone().ok_or_else(|| anyhow::anyhow!("Anfrage lässt sich nicht wiederholen"))?;
            let resp = again.send().await.map_err(unreachable)?;
            tries += 1;
            // Zu viele Anfragen auf einmal, etwa beim Import: kurz warten und noch einmal.
            if resp.status() != StatusCode::TOO_MANY_REQUESTS || tries == MAX_TRIES {
                break resp;
            }
            tokio::time::sleep(Duration::from_secs(tries)).await;
        };
        match resp.status() {
            StatusCode::NOT_FOUND => Err(AppError::NotFound),
            StatusCode::UNAUTHORIZED => Err(AppError::Upstream("TMDB lehnt den Schlüssel ab. Bitte TMDB_API_KEY in der .env prüfen.".into())),
            status if !status.is_success() => {
                tracing::warn!(%status, path, "tmdb answered with an error");
                Err(AppError::Upstream("TMDB antwortet gerade nicht richtig. Versuch es später noch einmal.".into()))
            }
            _ => resp.json().await.map_err(unreachable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fake_tmdb;

    #[tokio::test]
    async fn beide_arten_von_schluesseln_gehen() {
        let base = fake_tmdb().await;
        for key in ["kurz", "lang.mit.punkten"] {
            let tmdb = Tmdb::new(base.clone(), base.clone(), Some(key.into())).unwrap();
            assert_eq!(tmdb.title(Kind::Film, 949).await.unwrap().title, "Heat", "{key}");
        }
    }

    #[tokio::test]
    async fn fehler_nennen_die_ursache_aber_nie_den_schluessel() {
        let base = fake_tmdb().await;
        for (base, key, expected) in [
            (base.as_str(), None, "TMDB_API_KEY"),
            (base.as_str(), Some("falsch"), "lehnt den Schlüssel ab"),
            ("http://127.0.0.1:1", Some("geheim"), "nicht erreichbar"),
        ] {
            let tmdb = Tmdb::new(base.into(), base.into(), key.map(Into::into)).unwrap();
            let text = tmdb.title(Kind::Film, 949).await.unwrap_err().to_string();
            assert!(text.contains(expected), "{text}");
            assert!(!text.contains("geheim"));
        }
    }

    #[test]
    fn trailer_deutsch_zuerst_und_nur_von_youtube() {
        let video = |key: &str, site: &str, kind: &str, lang: &str, official: bool| serde_json::from_value::<Video>(serde_json::json!({ "key": key, "site": site, "type": kind, "iso_639_1": lang, "official": official })).unwrap();
        let en = || video("en_1", "YouTube", "Trailer", "en", true);
        assert_eq!(trailer(vec![en(), video("de-1", "YouTube", "Trailer", "de", false), video("de-2", "YouTube", "Trailer", "de", true)]).as_deref(), Some("de-2"));
        assert_eq!(trailer(vec![video("x", "Vimeo", "Trailer", "de", true), video("y", "YouTube", "Clip", "de", true), video("a&b=c", "YouTube", "Trailer", "de", true), en()]).as_deref(), Some("en_1"));
        assert_eq!(trailer(vec![]), None);
    }

    #[test]
    fn jahr_am_ende_der_suche() {
        assert_eq!(split_year("Obsession 2026"), Some(("Obsession", "2026")));
        assert_eq!(split_year("Obsession (2026)"), Some(("Obsession", "2026")));
        for query in ["Obsession", "2012", "Apollo 13", "Raum 9999", "Heat +199"] {
            assert_eq!(split_year(query), None, "{query}");
        }
    }

    #[test]
    fn jahr_darf_fehlen() {
        let year = |raw: serde_json::Value| serde_json::from_value::<Raw>(raw).unwrap().into_title(Kind::Serie).year;
        assert_eq!(year(serde_json::json!({ "id": 1, "name": "A", "first_air_date": "1995-12-15" })), Some(1995));
        assert_eq!(year(serde_json::json!({ "id": 1, "name": "A", "first_air_date": "" })), None);
        assert_eq!(year(serde_json::json!({ "id": 1, "name": "A" })), None);
    }
}
