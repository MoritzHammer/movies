//! Watchlist: was der Nutzer noch sehen will. Eine Zeile je Titel.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use bauhaus_kit::{AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};

use crate::{diary::found, titles, tmdb::Kind, tmdb::Title, Movies};

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/watchlist", get(list).post(add))
        .route("/watchlist/{id}", delete(remove))
        .route("/watchlist/{id}/restore", post(restore))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Item {
    id: i64,
    #[serde(flatten)]
    #[sqlx(flatten)]
    title: Title,
}

#[derive(Deserialize)]
struct NewItem {
    kind: Kind,
    tmdb_id: i64,
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Item>>> {
    let rows = sqlx::query_as(
        "SELECT w.id, t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime
         FROM watchlist w JOIN titles t ON t.id = w.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = w.user_id
         WHERE w.user_id = ? AND w.deleted_at IS NULL ORDER BY w.created_at DESC, w.id DESC",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

/// Steht der Titel schon auf der Liste, bleibt er an seinem Platz.
async fn add(State(app): State<Movies>, user: CurrentUser, Json(input): Json<NewItem>) -> AppResult<(StatusCode, Json<serde_json::Value>)> {
    let title_id = titles::title_id(&app, input.kind, input.tmdb_id).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO watchlist (user_id, title_id) VALUES (?, ?)
         ON CONFLICT (user_id, title_id) DO UPDATE SET deleted_at = NULL,
            created_at = CASE WHEN deleted_at IS NULL THEN created_at ELSE excluded.created_at END
         RETURNING id",
    )
    .bind(user.id)
    .bind(title_id)
    .fetch_one(&app.kit.db)
    .await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))))
}

async fn remove(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE watchlist SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ? AND deleted_at IS NULL")
        .bind(id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

async fn restore(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE watchlist SET deleted_at = NULL WHERE id = ? AND user_id = ?").bind(id).bind(user.id).execute(&app.kit.db).await?;
    found(done.rows_affected())
}

/// Nimmt den Titel von der Liste, falls er darauf steht, und gibt die Zeile für „Rückgängig“ zurück.
pub async fn take_off(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64) -> AppResult<Option<i64>> {
    let id = sqlx::query_scalar(
        "UPDATE watchlist SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL RETURNING id",
    )
    .bind(user.id)
    .bind(title_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(id)
}

pub async fn active_id(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<Option<i64>> {
    let id = sqlx::query_scalar(
        "SELECT w.id FROM watchlist w JOIN titles t ON t.id = w.title_id
         WHERE w.user_id = ? AND w.deleted_at IS NULL AND t.kind = ? AND t.tmdb_id = ?",
    )
    .bind(user.id)
    .bind(kind)
    .bind(tmdb_id)
    .fetch_optional(&app.kit.db)
    .await?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    async fn add(app: &Router, user: &str, kind: &str, tmdb_id: i64) -> i64 {
        let (status, item) = call(app, user, "POST", "/api/watchlist", Some(json!({ "kind": kind, "tmdb_id": tmdb_id }))).await;
        assert_eq!(status, 201);
        item["id"].as_i64().unwrap()
    }

    async fn titles(app: &Router, user: &str) -> Vec<String> {
        let (_, list) = call(app, user, "GET", "/api/watchlist", None).await;
        list.as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap().to_string()).collect()
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("watchlist").await;
        let path = format!("/api/watchlist/{}", add(&app, "alice", "film", 949).await);
        assert_eq!(call(&app, "bob", "GET", "/api/watchlist", None).await, (200, json!([])));
        assert_eq!(call(&app, "bob", "DELETE", &path, None).await.0, 404);
        assert_eq!(call(&app, "alice", "DELETE", &path, None).await.0, 204);
        assert_eq!(call(&app, "bob", "POST", &format!("{path}/restore"), None).await.0, 404);
        assert_eq!(call(&app, "alice", "POST", &format!("{path}/restore"), None).await.0, 204);

        // Sieht Bob den Film, bleibt er auf Alices Liste.
        let seen = json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02" });
        let (_, entry) = call(&app, "bob", "POST", "/api/diary", Some(seen)).await;
        assert_eq!(entry["watchlist_id"], Value::Null);
        assert_eq!(titles(&app, "alice").await, ["Heat"]);
        assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1[0]["runtime"], 170);
    }

    #[tokio::test]
    async fn doppelt_hinzufuegen_ergibt_eine_zeile() {
        let (_, app) = app("watchlist-doppelt").await;
        let first = add(&app, "alice", "film", 949).await;
        assert_eq!(add(&app, "alice", "film", 949).await, first);
        assert_eq!(titles(&app, "alice").await, ["Heat"]);
        assert_eq!(call(&app, "alice", "DELETE", &format!("/api/watchlist/{first}"), None).await.0, 204);
        assert_eq!(add(&app, "alice", "film", 949).await, first);
        assert_eq!(titles(&app, "alice").await, ["Heat"]);
    }

    #[tokio::test]
    async fn gesehenes_verschwindet_eine_staffel_nicht() {
        let (_, app) = app("watchlist-gesehen").await;
        add(&app, "alice", "serie", 1396).await;
        let id = add(&app, "alice", "film", 949).await;
        let (_, entry) = call(&app, "alice", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02" }))).await;
        assert_eq!(entry["watchlist_id"], id);
        let mut show = json!({ "kind": "serie", "tmdb_id": 1396, "season": 1, "watched_on": "2026-01-02" });
        call(&app, "alice", "POST", "/api/diary", Some(show.clone())).await;
        assert_eq!(titles(&app, "alice").await, ["Breaking Bad"]);
        show["season"] = Value::Null;
        call(&app, "alice", "POST", "/api/diary", Some(show)).await;
        assert!(titles(&app, "alice").await.is_empty());
    }
}
