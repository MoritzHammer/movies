//! Was ein Nutzer beim Wischen mit anderen entschieden hat. Ein Ja rückt den Film in späteren Runden nach vorn, ein Nein hält ihn eine
//! Weile heraus (`draw`). Nur der Nutzer selbst sieht seine Entscheidungen, und er kann jede zurücknehmen.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use bauhaus_kit::{AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::{
    diary::found,
    discover::{self, Entry},
    tmdb::Kind,
    Movies,
};

pub fn routes(app: Movies) -> Router {
    Router::new().route("/decisions", get(list)).route("/decisions/{kind}/{tmdb_id}", put(change).delete(forget)).with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Decision {
    kind: Kind,
    tmdb_id: i64,
    title: String,
    poster: Option<String>,
    yes: bool,
}

#[derive(Deserialize)]
struct Change {
    yes: bool,
}

/// `yes` leer vergisst die Entscheidung.
pub async fn remember(db: &mut SqliteConnection, user: i64, kind: Kind, tmdb_id: i64, yes: Option<bool>, genres: Option<String>) -> AppResult<()> {
    match yes {
        Some(yes) => sqlx::query("INSERT OR REPLACE INTO decisions (user_id, kind, tmdb_id, yes, genres) VALUES (?, ?, ?, ?, ?)").bind(user).bind(kind).bind(tmdb_id).bind(yes).bind(genres.unwrap_or_default()),
        None => sqlx::query("DELETE FROM decisions WHERE user_id = ? AND kind = ? AND tmdb_id = ?").bind(user).bind(kind).bind(tmdb_id),
    }
    .execute(db)
    .await?;
    Ok(())
}

/// Die neuesten zuerst. Fällt TMDB aus, steht bei lange nicht Gezeigtem nur die Nummer.
async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Decision>>> {
    let ids: Vec<(Kind, i64)> = sqlx::query_as("SELECT kind, tmdb_id FROM decisions WHERE user_id = ?").bind(user.id).fetch_all(&app.kit.db).await?;
    discover::refresh(&app, &ids.into_iter().map(|(kind, id)| Entry { kind, ..Entry::new(id, String::new(), None) }).collect::<Vec<_>>()).await?;
    let rows = sqlx::query_as(
        "SELECT d.kind, d.tmdb_id, COALESCE(t.title, l.title, 'Nummer ' || d.tmdb_id) AS title, COALESCE(c.path, t.poster, l.poster) AS poster, d.yes
         FROM decisions d LEFT JOIN titles t ON t.kind = d.kind AND t.tmdb_id = d.tmdb_id LEFT JOIN list_titles l ON l.kind = d.kind AND l.tmdb_id = d.tmdb_id
         LEFT JOIN poster_choices c ON c.title_id = t.id AND c.user_id = d.user_id
         WHERE d.user_id = ? ORDER BY d.decided_at DESC, d.tmdb_id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

/// Ändert eine vorhandene Entscheidung, oder holt sie mit „Rückgängig“ zurück.
async fn change(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>, Json(input): Json<Change>) -> AppResult<StatusCode> {
    let genres: Option<String> = app.tmdb.title(kind, tmdb_id).await?.about.genres;
    let mut db = app.kit.db.acquire().await?;
    remember(&mut db, user.id, kind, tmdb_id, Some(input.yes), genres).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn forget(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<StatusCode> {
    let done = sqlx::query("DELETE FROM decisions WHERE user_id = ? AND kind = ? AND tmdb_id = ?").bind(user.id).bind(kind).bind(tmdb_id).execute(&app.kit.db).await?;
    found(done.rows_affected())
}
