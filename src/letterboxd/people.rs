//! Bewertungen der Leute, denen der Nutzer bei Letterboxd folgt, für „Entdecken“.
//!
//! Wem jemand folgt, steht weder im Feed noch im Export, deshalb trägt der Nutzer die Namen selbst ein.
//! Gelesen wird je Person nur der öffentliche Feed. Die Bewertungen gehören allen, wer wem folgt nur dem Nutzer selbst.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};
use tokio::task::JoinSet;

use super::feed::{self, Feed};
use crate::{
    discover::{self, Entry},
    tmdb::Kind,
    Movies,
};

/// Jede Person kostet eine Anfrage je Stunde.
const MAX_PEOPLE: usize = 50;
/// So viele Titel zeigt „Entdecken“ höchstens.
const MAX_TITLES: usize = 60;
const PARALLEL: usize = 4;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/letterboxd/people", get(list).post(add))
        .route("/letterboxd/people/{username}", delete(remove))
        .route("/discover/people", get(ratings))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Profile {
    username: String,
    name: String,
    problem: Option<String>,
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Profile>>> {
    let people = sqlx::query_as(
        "SELECT p.username, p.name, p.problem FROM letterboxd_people f JOIN letterboxd_profiles p ON p.username = f.username
         WHERE f.user_id = ? ORDER BY p.name COLLATE NOCASE, p.username",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(people))
}

#[derive(Deserialize)]
struct Names {
    names: String,
}

#[derive(Serialize)]
struct Added {
    added: usize,
    /// Was sich keiner Person zuordnen ließ, so wie es eingegeben wurde.
    unknown: Vec<String>,
}

/// Ein Name je Zeile oder mit Komma getrennt. Bei geteilten Links steht oft Text davor, dann zählt nur der Link.
fn pieces(input: &str) -> Vec<&str> {
    input
        .split(['\n', '\r', ',', ';'])
        .flat_map(|line| {
            let links: Vec<&str> = line.split_whitespace().filter(|word| word.contains("letterboxd.com/")).collect();
            if links.is_empty() { vec![line.trim()] } else { links }
        })
        .filter(|piece| !piece.is_empty())
        .collect()
}

async fn add(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Names>) -> AppResult<Json<Added>> {
    let mut unknown = vec![];
    let mut names = BTreeSet::new();
    for piece in pieces(&input.names) {
        match feed::username(piece) {
            Some(name) => { names.insert(name); }
            None => unknown.push(piece.to_string()),
        }
    }
    let followed: Vec<String> = sqlx::query_scalar("SELECT username FROM letterboxd_people WHERE user_id = ?").bind(user.id).fetch_all(&app.kit.db).await?;
    names.retain(|name| !followed.contains(name));
    if followed.len() + names.len() > MAX_PEOPLE {
        return Err(AppError::bad(format!("Mehr als {MAX_PEOPLE} Personen gehen nicht.")));
    }

    let names: Vec<String> = names.into_iter().collect();
    let mut added = 0;
    for batch in names.chunks(PARALLEL) {
        let mut tasks = JoinSet::new();
        for name in batch.iter().cloned() {
            let app = app.clone();
            tasks.spawn(async move { (app.letterboxd.feed(&name).await, name) });
        }
        while let Some(done) = tasks.join_next().await {
            let (found, name) = done?;
            if matches!(found, Err(AppError::NotFound)) {
                unknown.push(name);
                continue;
            }
            // Antwortet Letterboxd gerade nicht, bleibt die Person gemerkt und kommt mit dem nächsten Abgleich.
            let mut tx = begin_write(&app.kit.db).await?;
            sqlx::query("INSERT INTO letterboxd_profiles (username, name) VALUES (?1, ?1) ON CONFLICT DO NOTHING").bind(&name).execute(&mut *tx).await?;
            sqlx::query("INSERT INTO letterboxd_people (user_id, username) VALUES (?, ?) ON CONFLICT DO NOTHING").bind(user.id).bind(&name).execute(&mut *tx).await?;
            store(&mut tx, &name, found).await?;
            tx.commit().await?;
            added += 1;
        }
    }
    Ok(Json(Added { added, unknown }))
}

async fn remove(State(app): State<Movies>, user: CurrentUser, Path(username): Path<String>) -> AppResult<StatusCode> {
    let mut tx = begin_write(&app.kit.db).await?;
    let gone = sqlx::query("DELETE FROM letterboxd_people WHERE user_id = ? AND username = ?").bind(user.id).bind(&username).execute(&mut *tx).await?;
    if gone.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    drop_unfollowed(&mut tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Von Leuten, denen niemand mehr folgt, bleibt nichts gespeichert.
async fn drop_unfollowed(tx: &mut Transaction<'static, Sqlite>) -> AppResult<()> {
    sqlx::query("DELETE FROM letterboxd_profiles WHERE username NOT IN (SELECT username FROM letterboxd_people)").execute(&mut **tx).await?;
    Ok(())
}

pub async fn sync_all(app: &Movies) -> AppResult<()> {
    let mut tx = begin_write(&app.kit.db).await?;
    drop_unfollowed(&mut tx).await?;
    tx.commit().await?;
    let names: Vec<String> = sqlx::query_scalar("SELECT username FROM letterboxd_profiles ORDER BY username").fetch_all(&app.kit.db).await?;
    // Nacheinander, damit Letterboxd nicht viele Anfragen auf einmal bekommt.
    for name in names {
        let found = app.letterboxd.feed(&name).await;
        let mut tx = begin_write(&app.kit.db).await?;
        store(&mut tx, &name, found).await?;
        tx.commit().await?;
    }
    Ok(())
}

/// Ersetzt, was von dieser Person gespeichert ist. Bei einem Fehler bleibt das Alte stehen.
async fn store(tx: &mut Transaction<'static, Sqlite>, username: &str, found: AppResult<Feed>) -> AppResult<()> {
    let feed = match found {
        Ok(feed) => feed,
        Err(err) => {
            let problem = match err {
                AppError::NotFound => "Diesen Namen gibt es bei Letterboxd nicht mehr.".into(),
                other => other.to_string(),
            };
            sqlx::query("UPDATE letterboxd_profiles SET problem = ? WHERE username = ?").bind(problem).bind(username).execute(&mut **tx).await?;
            return Ok(());
        }
    };
    let known = sqlx::query("UPDATE letterboxd_profiles SET name = COALESCE(?, username), problem = NULL, checked_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE username = ?")
        .bind(feed.name)
        .bind(username)
        .execute(&mut **tx)
        .await?;
    // Während der Anfrage entfernt.
    if known.rows_affected() == 0 {
        return Ok(());
    }
    sqlx::query("DELETE FROM letterboxd_ratings WHERE username = ?").bind(username).execute(&mut **tx).await?;
    for item in feed.items {
        let Some(rating) = item.rating else { continue };
        sqlx::query("INSERT OR REPLACE INTO letterboxd_ratings (username, entry, kind, tmdb_id, title, year, day, rating) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(username)
            .bind(item.entry)
            .bind(item.kind)
            .bind(item.tmdb_id)
            .bind(item.title)
            .bind(item.year)
            .bind(item.date)
            .bind(rating)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Rated {
    username: String,
    name: String,
    kind: Kind,
    tmdb_id: i64,
    title: String,
    year: Option<i64>,
    day: String,
    rating: i64,
}

#[derive(Serialize)]
struct By {
    #[serde(skip)]
    username: String,
    name: String,
    rating: i64,
    day: String,
}

/// Ein Titel und wer ihn bewertet hat, die neueste Bewertung zuerst.
#[derive(Serialize)]
struct Film {
    #[serde(flatten)]
    title: discover::Row,
    by: Vec<By>,
}

#[derive(Serialize)]
struct Shown {
    people: i64,
    films: Vec<Film>,
    /// Plakate fehlen, weil TMDB nicht antwortet.
    problem: Option<String>,
}

async fn ratings(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Shown>> {
    let people = sqlx::query_scalar("SELECT COUNT(*) FROM letterboxd_people WHERE user_id = ?").bind(user.id).fetch_one(&app.kit.db).await?;
    let rows: Vec<Rated> = sqlx::query_as(
        "SELECT r.username, p.name, r.kind, r.tmdb_id, r.title, r.year, r.day, r.rating FROM letterboxd_people f
            JOIN letterboxd_profiles p ON p.username = f.username JOIN letterboxd_ratings r ON r.username = f.username
         WHERE f.user_id = ? ORDER BY r.day DESC, r.entry DESC",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let mut entries: Vec<Entry> = vec![];
    let mut voices: Vec<Vec<By>> = vec![];
    let mut places = HashMap::new();
    for row in rows {
        let place = *places.entry((row.kind, row.tmdb_id)).or_insert(entries.len());
        if place == entries.len() {
            entries.push(Entry { kind: row.kind, ..Entry::new(row.tmdb_id, row.title, row.year) });
            voices.push(vec![]);
        }
        // Hat jemand einen Film zweimal bewertet, gilt das Neueste.
        if voices[place].iter().all(|by| by.username != row.username) {
            voices[place].push(By { username: row.username, name: row.name, rating: row.rating, day: row.day });
        }
    }
    entries.truncate(MAX_TITLES);
    let problem = discover::refresh(&app, &entries).await?;
    let films = discover::mine(&app, &user, &entries).await?.into_iter().zip(voices).map(|(title, by)| Film { title, by }).collect();
    Ok(Json(Shown { people, films, problem }))
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn namen_untereinander_mit_komma_und_als_link() {
        assert_eq!(
            pieces("anna, @ben\r\n\nSchau mal: https://letterboxd.com/cleo/ https://letterboxd.com/dan/\nDave Vis"),
            ["anna", "@ben", "https://letterboxd.com/cleo/", "https://letterboxd.com/dan/", "Dave Vis"]
        );
    }
}
