//! Übernimmt neue Einträge aus dem öffentlichen Letterboxd-Feed ins Tagebuch, je Nutzer.
//!
//! Regeln: Dieselbe Sichtung ist derselbe Titel am selben Tag. Von Hand Eingetragenes oder Geändertes
//! bleibt, wie es ist, und hier Gelöschtes kommt nicht zurück. Was von Letterboxd stammt, folgt den Änderungen dort.
//! Bewertungen ohne Sehtag (IMDb) an anderen Tagen bleiben stehen, denn der Feed meldet neue Sichtungen.

mod feed;
mod people;

use std::{
    collections::HashMap,
    time::Duration,
};

use axum::{
    extract::State,
    http::StatusCode,
    routing::get,
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};

use crate::{corrections::Rules, titles, watchlist, Movies};
use feed::Item;
pub use feed::Letterboxd;

/// Der Feed enthält nur die letzten rund zehn Einträge, deshalb öfter als einmal am Tag.
const EVERY: Duration = Duration::from_secs(60 * 60);

pub fn routes(app: Movies) -> Router {
    Router::new().route("/letterboxd", get(show).put(connect).delete(disconnect)).with_state(app.clone()).merge(people::routes(app))
}

#[derive(Default, Serialize, sqlx::FromRow)]
struct Status {
    username: Option<String>,
    checked_at: Option<String>,
    problem: Option<String>,
}

#[derive(Deserialize)]
struct Connect {
    username: String,
}

async fn show(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Status>> {
    let status = sqlx::query_as("SELECT username, checked_at, problem FROM letterboxd_feeds WHERE user_id = ?").bind(user.id).fetch_optional(&app.kit.db).await?;
    Ok(Json(status.unwrap_or_default()))
}

/// Verbindet und gleicht sofort ab. Mit demselben Namen heißt das: jetzt noch einmal abgleichen.
async fn connect(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Connect>) -> AppResult<Json<serde_json::Value>> {
    let username = feed::username(&input.username).ok_or_else(|| AppError::bad("Das ist kein Name bei Letterboxd."))?;
    let items = match app.letterboxd.feed(&username).await {
        Err(AppError::NotFound) => return Err(AppError::bad(format!("„{username}“ gibt es bei Letterboxd nicht."))),
        feed => feed?.items,
    };
    sqlx::query("INSERT INTO letterboxd_feeds (user_id, username) VALUES (?, ?) ON CONFLICT (user_id) DO UPDATE SET username = excluded.username")
        .bind(user.id)
        .bind(&username)
        .execute(&app.kit.db)
        .await?;
    let found = items.len();
    let result = take_over(&app, &user, items).await;
    note(&app, user.id, &result).await?;
    Ok(Json(serde_json::json!({ "found": found, "new": result? })))
}

async fn disconnect(State(app): State<Movies>, user: CurrentUser) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM letterboxd_feeds WHERE user_id = ?").bind(user.id).execute(&app.kit.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn sync_hourly(app: Movies) {
    let mut hour = tokio::time::interval(EVERY);
    loop {
        hour.tick().await;
        if let Err(err) = sync_all(&app).await {
            tracing::warn!(error = ?err, "letterboxd sync failed");
        }
        if let Err(err) = people::sync_all(&app).await {
            tracing::warn!(error = ?err, "letterboxd sync of other people failed");
        }
    }
}

async fn sync_all(app: &Movies) -> AppResult<()> {
    let feeds: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT u.id, u.username, f.username FROM letterboxd_feeds f JOIN users u ON u.id = f.user_id").fetch_all(&app.kit.db).await?;
    for (id, username, name) in feeds {
        let user = CurrentUser { id, username, display_name: None };
        let result = match app.letterboxd.feed(&name).await {
            Ok(feed) => take_over(app, &user, feed.items).await,
            Err(AppError::NotFound) => Err(AppError::Upstream(format!("„{name}“ gibt es bei Letterboxd nicht mehr."))),
            Err(err) => Err(err),
        };
        note(app, id, &result).await?;
    }
    Ok(())
}

/// Merkt sich, wie der Abgleich ausging. Einzelheiten zu internen Fehlern stehen nur im Log.
async fn note(app: &Movies, user_id: i64, result: &AppResult<usize>) -> AppResult<()> {
    if let Err(err) = result {
        tracing::warn!(error = ?err, "letterboxd entries not taken over");
    }
    let problem = result.as_ref().err().map(ToString::to_string);
    sqlx::query(
        "UPDATE letterboxd_feeds SET problem = ?1, checked_at = CASE WHEN ?1 IS NULL THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') ELSE checked_at END WHERE user_id = ?2",
    )
    .bind(problem)
    .bind(user_id)
    .execute(&app.kit.db)
    .await?;
    Ok(())
}

/// Gibt die Zahl der neuen Einträge zurück. Fällt TMDB mittendrin aus, bleibt übernommen, was schon da ist,
/// und der Rest kommt beim nächsten Mal.
async fn take_over(app: &Movies, user: &CurrentUser, items: Vec<Item>) -> AppResult<usize> {
    let known: HashMap<i64, i64> =
        sqlx::query_as("SELECT entry, viewing_id FROM letterboxd_entries WHERE user_id = ?").bind(user.id).fetch_all(&app.kit.db).await?.into_iter().collect();
    // Titel vor der Schreibsperre holen, TMDB kann dauern.
    let mut title_ids = HashMap::new();
    let mut problem = None;
    for item in items.iter().filter(|i| !known.contains_key(&i.entry)) {
        match titles::title_id(app, user, item.kind, item.tmdb_id).await {
            Ok(id) => { title_ids.insert(item.entry, id); }
            Err(AppError::NotFound) => tracing::warn!(entry = item.entry, "title of letterboxd entry unknown to tmdb"),
            Err(err) => {
                problem = Some(err);
                break;
            }
        }
    }

    let current = serde_json::to_string(&items.iter().map(|i| i.entry).collect::<Vec<_>>())?;
    let mut new = 0;
    let mut tx = begin_write(&app.kit.db).await?;
    let rules = Rules::load(&mut tx, user.id).await?;
    for item in &items {
        let linked: Option<i64> = sqlx::query_scalar("SELECT viewing_id FROM letterboxd_entries WHERE user_id = ? AND entry = ?")
            .bind(user.id)
            .bind(item.entry)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(viewing_id) = linked {
            follow(&mut tx, user, viewing_id, item).await?;
        } else if let Some(title_id) = title_ids.get(&item.entry).and_then(|&id| rules.apply(id, &item.date)) {
            new += usize::from(link(&mut tx, user, title_id, item, &current).await?);
        }
    }
    tx.commit().await?;
    match problem {
        Some(err) => Err(err),
        None => Ok(new),
    }
}

/// Zieht Änderungen von Letterboxd nach, solange die Sichtung nicht von Hand stammt.
/// Eine Bewertung geht dabei nie verloren.
async fn follow(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, viewing_id: i64, item: &Item) -> AppResult<()> {
    sqlx::query(
        "UPDATE viewings SET watched_on = ?1, vague = NULL, before_year = NULL, rating = COALESCE(?2, rating), source = 'letterboxd'
         WHERE id = ?3 AND user_id = ?4 AND deleted_at IS NULL AND source IS NOT NULL",
    )
    .bind(&item.date)
    .bind(item.rating)
    .bind(viewing_id)
    .bind(user.id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Verknüpft einen neuen Eintrag mit der Sichtung vom selben Tag, auch mit einer nachgetragenen, zu der der Tag passt, oder legt sie an. true heißt angelegt.
async fn link(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64, item: &Item, current: &str) -> AppResult<bool> {
    // Gehört die Sichtung schon zu einem anderen Eintrag, der noch im Feed steht, sind es wirklich zwei.
    let same_day: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM viewings v WHERE user_id = ?1 AND title_id = ?2 AND ?3 BETWEEN watched_on AND seen_by AND season IS NULL AND deleted_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM letterboxd_entries e WHERE e.viewing_id = v.id AND e.entry IN (SELECT value FROM json_each(?4)))
         ORDER BY vague IS NOT NULL, source IS NOT NULL, id LIMIT 1",
    )
    .bind(user.id)
    .bind(title_id)
    .bind(&item.date)
    .bind(current)
    .fetch_optional(&mut **tx)
    .await?;
    let viewing_id = match same_day {
        Some(id) => {
            follow(tx, user, id, item).await?;
            id
        }
        None => {
            watchlist::take_off(tx, user, title_id).await?;
            sqlx::query_scalar("INSERT INTO viewings (user_id, title_id, watched_on, rating, source) VALUES (?, ?, ?, ?, 'letterboxd') RETURNING id")
                .bind(user.id)
                .bind(title_id)
                .bind(&item.date)
                .bind(item.rating)
                .fetch_one(&mut **tx)
                .await?
        }
    };
    sqlx::query("INSERT INTO letterboxd_entries (user_id, entry, viewing_id) VALUES (?, ?, ?)")
        .bind(user.id)
        .bind(item.entry)
        .bind(viewing_id)
        .execute(&mut **tx)
        .await?;
    Ok(same_day.is_none())
}

#[cfg(test)]
mod tests;
