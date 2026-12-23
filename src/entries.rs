//! Beispiel für einen Bereich der App: Einträge mit Bewertung, je Nutzer getrennt.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser, Kit};
use serde::{Deserialize, Serialize};

pub fn routes(kit: Kit) -> Router {
    Router::new()
        .route("/entries", get(list).post(create))
        .route("/entries/{id}", put(update).delete(remove))
        .route("/entries/{id}/restore", post(restore))
        .with_state(kit)
}

#[derive(Serialize, sqlx::FromRow)]
struct Entry {
    id: i64,
    title: String,
    rating: Option<i64>,
    created_at: String,
}

#[derive(Deserialize)]
struct EntryInput {
    title: String,
    rating: Option<i64>,
}

impl EntryInput {
    fn check(self) -> AppResult<Self> {
        let title = self.title.trim().to_string();
        if title.is_empty() || title.chars().count() > 200 {
            return Err(AppError::bad("Der Titel braucht 1 bis 200 Zeichen."));
        }
        if self.rating.is_some_and(|r| !(1..=10).contains(&r)) {
            return Err(AppError::bad("Die Bewertung liegt zwischen einem halben und fünf Sternen."));
        }
        Ok(Self { title, rating: self.rating })
    }
}

async fn list(State(kit): State<Kit>, user: CurrentUser) -> AppResult<Json<Vec<Entry>>> {
    let rows = sqlx::query_as(
        "SELECT id, title, rating, created_at FROM entries
         WHERE user_id = ? AND deleted_at IS NULL ORDER BY created_at DESC, id DESC",
    )
    .bind(user.id)
    .fetch_all(&kit.db)
    .await?;
    Ok(Json(rows))
}

async fn create(State(kit): State<Kit>, user: CurrentUser, Json(input): Json<EntryInput>) -> AppResult<(StatusCode, Json<Entry>)> {
    let input = input.check()?;
    let entry = sqlx::query_as("INSERT INTO entries (user_id, title, rating) VALUES (?, ?, ?) RETURNING id, title, rating, created_at")
        .bind(user.id)
        .bind(input.title)
        .bind(input.rating)
        .fetch_one(&kit.db)
        .await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update(State(kit): State<Kit>, user: CurrentUser, Path(id): Path<i64>, Json(input): Json<EntryInput>) -> AppResult<Json<Entry>> {
    let input = input.check()?;
    sqlx::query_as(
        "UPDATE entries SET title = ?, rating = ? WHERE id = ? AND user_id = ? AND deleted_at IS NULL
         RETURNING id, title, rating, created_at",
    )
    .bind(input.title)
    .bind(input.rating)
    .bind(id)
    .bind(user.id)
    .fetch_optional(&kit.db)
    .await?
    .map(Json)
    .ok_or(AppError::NotFound)
}

/// Löschen setzt nur eine Marke, damit „Rückgängig“ alles zurückbringt.
async fn remove(State(kit): State<Kit>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    set_deleted(&kit, &user, id, true).await
}

async fn restore(State(kit): State<Kit>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    set_deleted(&kit, &user, id, false).await
}

async fn set_deleted(kit: &Kit, user: &CurrentUser, id: i64, deleted: bool) -> AppResult<StatusCode> {
    let done = sqlx::query(
        "UPDATE entries SET deleted_at = CASE WHEN ?1 THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END
         WHERE id = ?2 AND user_id = ?3 AND (deleted_at IS NULL) = ?1",
    )
    .bind(deleted)
    .bind(id)
    .bind(user.id)
    .execute(&kit.db)
    .await?;
    if done.rows_affected() == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::{call, config};
    use serde_json::{json, Value};

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = crate::build(config("isolation")).await.unwrap();
        let (status, entry) = call(&app, "alice", "POST", "/api/entries", Some(json!({ "title": "Geheim", "rating": 9 }))).await;
        assert_eq!(status, 201);
        let path = format!("/api/entries/{}", entry["id"]);

        assert_eq!(call(&app, "bob", "GET", "/api/entries", None).await, (200, json!([])));
        assert_eq!(call(&app, "bob", "PUT", &path, Some(json!({ "title": "x" }))).await.0, 404);
        assert_eq!(call(&app, "bob", "DELETE", &path, None).await.0, 404);
        assert_eq!(call(&app, "alice", "DELETE", &path, None).await.0, 204);
        assert_eq!(call(&app, "bob", "POST", &format!("{path}/restore"), None).await.0, 404);
        assert_eq!(call(&app, "alice", "POST", &format!("{path}/restore"), None).await.0, 204);

        let (_, list) = call(&app, "alice", "GET", "/api/entries", None).await;
        assert_eq!(list[0]["title"], "Geheim");
    }

    #[tokio::test]
    async fn eingaben_werden_geprueft() {
        let (_, app) = crate::build(config("eingaben")).await.unwrap();
        for bad in [json!({ "title": "  " }), json!({ "title": "a", "rating": 0 }), json!({ "title": "a", "rating": 11 })] {
            let (status, body): (u16, Value) = call(&app, "alice", "POST", "/api/entries", Some(bad)).await;
            assert_eq!(status, 400);
            assert!(body["message"].is_string());
        }
    }
}
