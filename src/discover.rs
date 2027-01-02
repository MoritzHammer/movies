//! „Entdecken“: Bestenlisten mit dem, was man davon kennt, und zufällige Filme, die noch fehlen.
//! Die Listen liegen fest in `lists/`, nur die von TMDB kommt frisch. Persönlich ist allein, was gesehen oder vorgemerkt ist.

mod lists;

use std::collections::HashSet;

use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::{
    tmdb::{Kind, Title},
    Movies,
};
use lists::{List, LISTS};
pub use lists::Entry;

const PARALLEL: usize = 8;
/// So lange gelten Name und Plakat eines Listenfilms.
const MAX_AGE: &str = "-1 month";
/// Die Liste, die TMDB selbst führt.
const TMDB: &str = "tmdb";
/// So viele Seiten bei TMDB, bis einer dabei ist, den man noch nicht kennt.
const TRIES: usize = 4;

/// Genres von Filmen mit ihrer Nummer bei TMDB.
const GENRES: [(i64, &str); 18] = [
    (12, "Abenteuer"),
    (28, "Action"),
    (16, "Animation"),
    (99, "Dokumentarfilm"),
    (18, "Drama"),
    (10751, "Familie"),
    (14, "Fantasy"),
    (36, "Historie"),
    (27, "Horror"),
    (35, "Komödie"),
    (10752, "Kriegsfilm"),
    (80, "Krimi"),
    (10749, "Liebesfilm"),
    (10402, "Musik"),
    (9648, "Mystery"),
    (878, "Science-Fiction"),
    (53, "Thriller"),
    (37, "Western"),
];

/// Genres von Serien. Horror und Thriller führt TMDB dort nicht, Nachrichten und Talkshows fehlen mit Absicht.
const SHOW_GENRES: [(i64, &str); 14] = [
    (10759, "Action & Adventure"),
    (16, "Animation"),
    (99, "Dokumentarfilm"),
    (18, "Drama"),
    (10751, "Familie"),
    (10762, "Kids"),
    (35, "Komödie"),
    (80, "Krimi"),
    (9648, "Mystery"),
    (10764, "Reality"),
    (10765, "Sci-Fi & Fantasy"),
    (10766, "Soap"),
    (10768, "War & Politics"),
    (37, "Western"),
];

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/discover", get(overview))
        .route("/discover/lists/{id}", get(list))
        .route("/discover/surprise", get(surprise))
        .route("/discover/genres/{id}", get(genre))
        .with_state(app)
}

#[derive(Serialize)]
struct Choice {
    id: &'static str,
    label: &'static str,
}

#[derive(Serialize)]
pub struct Genre {
    id: i64,
    name: &'static str,
}

/// Genres mit Nummer und Namen, wie TMDB sie nennt.
pub fn genre_names(kind: Kind) -> &'static [(i64, &'static str)] {
    match kind {
        Kind::Film => &GENRES,
        Kind::Serie => &SHOW_GENRES,
    }
}

/// Zur Auswahl, auch dort auf Deutsch, wo TMDB es nicht ist.
pub fn genres(kind: Kind) -> Vec<Genre> {
    let german = |name| match name {
        "Action & Adventure" => "Action und Abenteuer",
        "Sci-Fi & Fantasy" => "Science-Fiction und Fantasy",
        "War & Politics" => "Krieg und Politik",
        "Kids" => "Kinder",
        other => other,
    };
    genre_names(kind).iter().map(|&(id, name)| Genre { id, name: german(name) }).collect()
}

#[derive(Serialize)]
struct Overview {
    lists: Vec<Choice>,
    /// Das früheste Jahr der festen Listen, dort beginnt der Jahresfilter.
    oldest: i64,
    genres: Vec<Genre>,
}

/// Was es zur Auswahl gibt.
async fn overview(_: CurrentUser) -> Json<Overview> {
    let lists = [Choice { id: TMDB, label: "TMDB" }].into_iter().chain(LISTS.iter().map(|l| Choice { id: &l.id, label: &l.label })).collect();
    let oldest = LISTS.iter().flat_map(|l| &l.entries).filter_map(|e| e.year).min().unwrap_or(1900);
    Json(Overview { lists, oldest, genres: genres(Kind::Film) })
}

/// Ein Film einer Liste, wie der Nutzer ihn sieht.
#[derive(Serialize, sqlx::FromRow)]
pub struct Row {
    pub kind: Kind,
    pub tmdb_id: i64,
    title: String,
    /// Bei Preisen das Jahr der Verleihung.
    year: Option<i64>,
    rank: Option<i64>,
    poster: Option<String>,
    seen: bool,
    rating: Option<i64>,
    watchlist: bool,
}

#[derive(Serialize)]
struct Shown {
    title: &'static str,
    source: &'static str,
    url: &'static str,
    /// Das Jahr ist das der Verleihung, nicht das des Films.
    award: bool,
    entries: Vec<Row>,
    /// Plakate fehlen, weil TMDB nicht antwortet.
    problem: Option<String>,
}

/// Jahresfilter, beide Jahre zählen mit. Ohne Angabe ist die Seite offen.
#[derive(Deserialize)]
struct Years {
    von: Option<i64>,
    bis: Option<i64>,
}

impl Years {
    fn check(&self) -> AppResult<()> {
        let real = |year: Option<i64>| year.is_none_or(|y| (1800..=2200).contains(&y));
        if !real(self.von) || !real(self.bis) || matches!((self.von, self.bis), (Some(from), Some(to)) if from > to) {
            return Err(AppError::bad("Diese Jahre passen nicht zusammen."));
        }
        Ok(())
    }

    fn contains(&self, year: Option<i64>) -> bool {
        (self.von.is_none() || year >= self.von) && (self.bis.is_none() || year.is_some_and(|y| Some(y) <= self.bis))
    }
}

async fn list(State(app): State<Movies>, user: CurrentUser, Path(id): Path<String>, Query(years): Query<Years>) -> AppResult<Json<Shown>> {
    years.check()?;
    if id == TMDB {
        let films = app.tmdb.top_rated(years.von, years.bis).await?;
        let entries = films.into_iter().zip(1..).map(|(f, rank)| Entry { rank: Some(rank), poster: f.poster, ..Entry::new(f.tmdb_id, f.title, f.year) }).collect::<Vec<_>>();
        let entries = mine(&app, &user, &entries).await?;
        return Ok(Json(Shown { title: "Bestbewertete Filme bei TMDB", source: "TMDB, heute", url: "https://www.themoviedb.org/movie/top-rated", award: false, entries, problem: None }));
    }
    let list: &'static List = LISTS.iter().find(|l| l.id == id).ok_or(AppError::NotFound)?;
    let problem = refresh(&app, &list.entries).await?;
    let mut entries = mine(&app, &user, &list.entries).await?;
    // Der Platz bleibt der aus der ganzen Liste.
    entries.retain(|e| years.contains(e.year));
    Ok(Json(Shown { title: &list.title, source: &list.source, url: &list.url, award: list.award.is_some(), entries, problem }))
}

/// Ergänzt Plakat, deutschen Namen und was der Nutzer davon kennt. Die Reihenfolge der Liste bleibt.
pub async fn mine(app: &Movies, user: &CurrentUser, entries: &[Entry]) -> AppResult<Vec<Row>> {
    Ok(sqlx::query_as(
        "WITH list AS (SELECT key AS position, value ->> 'kind' AS kind, value ->> 'id' AS tmdb_id, value ->> 'title' AS title, value ->> 'year' AS year,
                value ->> 'rank' AS rank, value ->> 'poster' AS poster FROM json_each(?2))
         SELECT e.kind, e.tmdb_id, COALESCE(t.title, l.title, e.title) AS title, e.year, e.rank, COALESCE(c.path, t.poster, l.poster, e.poster) AS poster,
            EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL) AS seen,
            (SELECT v.rating FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL AND v.season IS NULL AND v.rating IS NOT NULL
                ORDER BY v.watched_on DESC, v.id DESC LIMIT 1) AS rating,
            EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL) AS watchlist
         FROM list e LEFT JOIN titles t ON t.kind = e.kind AND t.tmdb_id = e.tmdb_id LEFT JOIN list_titles l ON l.kind = e.kind AND l.tmdb_id = e.tmdb_id
            LEFT JOIN poster_choices c ON c.title_id = t.id AND c.user_id = ?1
         ORDER BY e.position",
    )
    .bind(user.id)
    .bind(serde_json::to_string(entries)?)
    .fetch_all(&app.kit.db)
    .await?)
}

/// Holt Namen und Plakate, die fehlen oder zu alt sind. Fällt TMDB aus, bleibt die Liste mit dem lesbar, was da ist.
pub async fn refresh(app: &Movies, entries: &[Entry]) -> AppResult<Option<String>> {
    let old: Vec<(Kind, i64)> = sqlx::query_as(
        "SELECT value ->> 'kind' AS kind, value ->> 'id' AS tmdb_id FROM json_each(?1) WHERE NOT EXISTS (SELECT 1 FROM list_titles l
            WHERE l.kind = value ->> 'kind' AND l.tmdb_id = value ->> 'id' AND l.fetched_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?2))",
    )
    .bind(serde_json::to_string(entries)?)
    .bind(MAX_AGE)
    .fetch_all(&app.kit.db)
    .await?;
    for batch in old.chunks(PARALLEL) {
        let mut tasks = JoinSet::new();
        for &(kind, id) in batch {
            let app = app.clone();
            tasks.spawn(async move { app.tmdb.brief(kind, id).await });
        }
        let (mut found, mut problem) = (vec![], None);
        while let Some(done) = tasks.join_next().await {
            match done? {
                Ok(title) => found.push(title),
                // Bei TMDB gelöscht: Der Name aus der Liste reicht.
                Err(AppError::NotFound) => {}
                Err(AppError::Upstream(text)) => problem = Some(text),
                Err(err) => return Err(err),
            }
        }
        let mut tx = begin_write(&app.kit.db).await?;
        for title in found {
            sqlx::query("INSERT OR REPLACE INTO list_titles (kind, tmdb_id, title, poster) VALUES (?, ?, ?, ?)")
                .bind(title.kind)
                .bind(title.tmdb_id)
                .bind(title.title)
                .bind(title.poster)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        if problem.is_some() {
            return Ok(problem);
        }
    }
    Ok(None)
}

/// Ein gezogener Film und warum er dabei ist.
#[derive(Serialize)]
struct Drawn {
    #[serde(flatten)]
    title: Title,
    reason: String,
}

#[derive(Deserialize)]
struct Draw {
    /// liste, preis oder tmdb. Leer heißt: irgendeine davon.
    #[serde(default)]
    quelle: String,
    /// Der zuletzt gezogene Film, damit er nicht gleich wiederkommt.
    nicht: Option<i64>,
}

/// Zieht einen Film, den der Nutzer weder gesehen noch vorgemerkt hat.
async fn surprise(State(app): State<Movies>, user: CurrentUser, Query(draw): Query<Draw>) -> AppResult<Json<Drawn>> {
    let source = match draw.quelle.as_str() {
        "" => ["liste", "preis", "tmdb"][random(&app, 3).await?],
        other => other,
    };
    let awards = match source {
        "tmdb" => return good_film(&app, &user, None, draw.nicht).await,
        "liste" => false,
        "preis" => true,
        _ => return Err(AppError::bad("Diese Quelle gibt es nicht.")),
    };
    let known = known(&app, &user, draw.nicht).await?;
    // Erst die Liste, dann der Film: So kommen auch die kurzen Listen dran.
    let open: Vec<(&List, Vec<&Entry>)> = LISTS
        .iter()
        .filter(|l| l.award.is_some() == awards)
        .map(|l| (l, l.entries.iter().filter(|e| e.kind == Kind::Film && !known.contains(&e.id)).collect::<Vec<_>>()))
        .filter(|(_, entries)| !entries.is_empty())
        .collect();
    if open.is_empty() {
        return Err(AppError::bad("Von diesen Listen kennst du schon alles. Nimm eine andere Quelle."));
    }
    let (list, entries) = &open[random(&app, open.len()).await?];
    let entry = entries[random(&app, entries.len()).await?];
    let reason = match (&list.award, entry.rank, entry.year) {
        (Some(award), _, Some(year)) => format!("{award} {year}"),
        (_, Some(rank), _) => format!("Platz {rank}: {}", list.title),
        _ => list.title.clone(),
    };
    Ok(Json(Drawn { title: details(&app, entry.id).await?, reason }))
}

async fn genre(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Query(draw): Query<Draw>) -> AppResult<Json<Drawn>> {
    if GENRES.iter().all(|(known, _)| *known != id) {
        return Err(AppError::NotFound);
    }
    good_film(&app, &user, Some(id), draw.nicht).await
}

async fn good_film(app: &Movies, user: &CurrentUser, genre: Option<i64>, not: Option<i64>) -> AppResult<Json<Drawn>> {
    let known = known(app, user, not).await?;
    let (mut films, pages) = app.tmdb.good_films(genre, 1).await?;
    for attempt in 0..TRIES {
        // Zum Schluss die erste Seite, falls die anderen nur Bekanntes enthielten.
        let page = if attempt + 1 == TRIES { 1 } else { 1 + random(app, pages.max(1) as usize).await? as u32 };
        if page != 1 || attempt > 0 {
            films = app.tmdb.good_films(genre, page).await?.0;
        }
        films.retain(|f| !known.contains(&f.tmdb_id));
        if !films.is_empty() {
            let film = &films[random(app, films.len()).await?];
            return Ok(Json(Drawn { title: details(app, film.tmdb_id).await?, reason: "Hoch bewertet bei TMDB".into() }));
        }
    }
    Err(AppError::bad("Hier habe ich nichts Neues gefunden. Zieh noch einmal."))
}

async fn details(app: &Movies, tmdb_id: i64) -> AppResult<Title> {
    app.tmdb.title(Kind::Film, tmdb_id).await.map_err(|err| match err {
        AppError::NotFound => AppError::Upstream("Diesen Film gibt es bei TMDB nicht mehr. Zieh noch einmal.".into()),
        other => other,
    })
}

/// Filme, die der Nutzer gesehen oder vorgemerkt hat, dazu der zuletzt gezogene.
async fn known(app: &Movies, user: &CurrentUser, not: Option<i64>) -> AppResult<HashSet<i64>> {
    let mut known: HashSet<i64> = sqlx::query_scalar(
        "SELECT t.tmdb_id FROM titles t WHERE t.kind = 'film' AND (
            EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL)
            OR EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL)
            OR EXISTS (SELECT 1 FROM favorites f WHERE f.title_id = t.id AND f.user_id = ?1))",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?
    .into_iter()
    .collect();
    known.extend(not);
    Ok(known)
}

/// Zufallszahl von 0 bis unter `below`. SQLite würfelt, das spart eine Abhängigkeit.
pub async fn random(app: &Movies, below: usize) -> AppResult<usize> {
    let number: i64 = sqlx::query_scalar("SELECT (random() & 0x7fffffffffffffff) % ?").bind(below as i64).fetch_one(&app.kit.db).await?;
    Ok(number as usize)
}

#[cfg(test)]
mod tests;
