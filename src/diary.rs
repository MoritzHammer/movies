//! Tagebuch: eine Zeile je Sichtung, mit Datum und freiwilliger Bewertung, je Nutzer getrennt.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser, Kit};
use serde::{Deserialize, Serialize};

use crate::{titles, Movies};

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/diary", get(list).post(create))
        .route("/diary/{id}", put(update).delete(remove))
        .route("/diary/{id}/restore", post(restore))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Entry {
    id: i64,
    title: String,
    original_title: String,
    year: Option<i64>,
    poster: Option<String>,
    watched_on: String,
    rating: Option<i64>,
}

#[derive(Deserialize)]
struct Viewing {
    watched_on: String,
    rating: Option<i64>,
}

#[derive(Deserialize)]
struct NewViewing {
    tmdb_id: i64,
    #[serde(flatten)]
    viewing: Viewing,
}

impl Viewing {
    async fn check(&self, kit: &Kit) -> AppResult<()> {
        if self.rating.is_some_and(|r| !(1..=10).contains(&r)) {
            return Err(AppError::bad("Die Bewertung liegt zwischen einem halben und fünf Sternen."));
        }
        // Ein Tag Spielraum, weil es anderswo schon morgen sein kann.
        let (valid, past): (bool, bool) = sqlx::query_as("SELECT date(?1) IS ?1, ?1 <= date('now', '+1 day')")
            .bind(&self.watched_on)
            .fetch_one(&kit.db)
            .await?;
        if !valid {
            return Err(AppError::bad("Das Datum ist ungültig."));
        }
        if !past {
            return Err(AppError::bad("Das Datum liegt in der Zukunft."));
        }
        Ok(())
    }
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Entry>>> {
    let rows = sqlx::query_as(
        "SELECT v.id, t.title, t.original_title, t.year, t.poster, v.watched_on, v.rating
         FROM viewings v JOIN titles t ON t.id = v.title_id
         WHERE v.user_id = ? AND v.deleted_at IS NULL ORDER BY v.watched_on DESC, v.id DESC",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

async fn create(State(app): State<Movies>, user: CurrentUser, Json(input): Json<NewViewing>) -> AppResult<(StatusCode, Json<serde_json::Value>)> {
    input.viewing.check(&app.kit).await?;
    let title_id = titles::film_id(&app, input.tmdb_id).await?;
    let id: i64 = sqlx::query_scalar("INSERT INTO viewings (user_id, title_id, watched_on, rating) VALUES (?, ?, ?, ?) RETURNING id")
        .bind(user.id)
        .bind(title_id)
        .bind(input.viewing.watched_on)
        .bind(input.viewing.rating)
        .fetch_one(&app.kit.db)
        .await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))))
}

async fn update(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Json(input): Json<Viewing>) -> AppResult<StatusCode> {
    input.check(&app.kit).await?;
    let done = sqlx::query("UPDATE viewings SET watched_on = ?, rating = ? WHERE id = ? AND user_id = ? AND deleted_at IS NULL")
        .bind(input.watched_on)
        .bind(input.rating)
        .bind(id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

/// Löschen setzt nur eine Marke, damit „Rückgängig“ alles zurückbringt.
async fn remove(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    set_deleted(&app.kit, &user, id, true).await
}

async fn restore(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    set_deleted(&app.kit, &user, id, false).await
}

async fn set_deleted(kit: &Kit, user: &CurrentUser, id: i64, deleted: bool) -> AppResult<StatusCode> {
    let done = sqlx::query(
        "UPDATE viewings SET deleted_at = CASE WHEN ?1 THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END
         WHERE id = ?2 AND user_id = ?3 AND (deleted_at IS NULL) = ?1",
    )
    .bind(deleted)
    .bind(id)
    .bind(user.id)
    .execute(&kit.db)
    .await?;
    found(done.rows_affected())
}

fn found(rows: u64) -> AppResult<StatusCode> {
    if rows == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::{app, app_with, UNREACHABLE};

    fn heat(date: &str, rating: Option<i64>) -> Option<Value> {
        Some(json!({ "tmdb_id": 949, "watched_on": date, "rating": rating }))
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("isolation").await;
        let (status, entry) = call(&app, "alice", "POST", "/api/diary", heat("2026-01-02", Some(9))).await;
        assert_eq!(status, 201);
        let path = format!("/api/diary/{}", entry["id"]);
        let change = Some(json!({ "watched_on": "2026-01-03", "rating": 1 }));

        assert_eq!(call(&app, "bob", "GET", "/api/diary", None).await, (200, json!([])));
        assert_eq!(call(&app, "bob", "PUT", &path, change).await.0, 404);
        assert_eq!(call(&app, "bob", "DELETE", &path, None).await.0, 404);
        assert_eq!(call(&app, "alice", "DELETE", &path, None).await.0, 204);
        assert_eq!(call(&app, "bob", "POST", &format!("{path}/restore"), None).await.0, 404);
        assert_eq!(call(&app, "alice", "POST", &format!("{path}/restore"), None).await.0, 204);

        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!(
            list,
            json!([{ "id": entry["id"], "title": "Heat", "original_title": "Heat", "year": 1995, "poster": "/heat.jpg", "watched_on": "2026-01-02", "rating": 9 }])
        );
    }

    #[tokio::test]
    async fn jede_sichtung_ist_ein_eigener_eintrag() {
        let (movies, app) = app("sichtungen").await;
        for (date, rating) in [("2025-05-01", Some(7)), ("2026-01-02", None)] {
            assert_eq!(call(&app, "alice", "POST", "/api/diary", heat(date, rating)).await.0, 201);
        }
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        let short: Vec<_> = list.as_array().unwrap().iter().map(|e| (e["watched_on"].as_str().unwrap(), e["rating"].as_i64())).collect();
        assert_eq!(short, [("2026-01-02", None), ("2025-05-01", Some(7))]);
        let films: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM titles").fetch_one(&movies.kit.db).await.unwrap();
        assert_eq!(films, 1);

        let path = format!("/api/diary/{}", list[0]["id"]);
        assert_eq!(call(&app, "alice", "PUT", &path, Some(json!({ "watched_on": "2024-02-29", "rating": 10 }))).await.0, 204);
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!((&list[1]["watched_on"], &list[1]["rating"]), (&json!("2024-02-29"), &json!(10)));
        assert_eq!(list[0]["rating"], 7);
    }

    #[tokio::test]
    async fn eingaben_werden_geprueft() {
        let (_, app) = app("eingaben").await;
        for (date, rating) in [("2026-02-30", None), ("gestern", None), ("now", None), ("", None), ("2999-01-01", None), ("2026-01-02", Some(0)), ("2026-01-02", Some(11))] {
            let (status, body) = call(&app, "alice", "POST", "/api/diary", heat(date, rating)).await;
            assert_eq!(status, 400, "{date}");
            assert!(body["message"].is_string());
        }
        let unknown = Some(json!({ "tmdb_id": 5, "watched_on": "2026-01-02" }));
        assert_eq!(call(&app, "alice", "POST", "/api/diary", unknown).await.0, 404);
    }

    #[tokio::test]
    async fn bekannte_filme_gehen_auch_ohne_tmdb() {
        let (movies, app) = app_with("ausfall", UNREACHABLE.into()).await;
        assert_eq!(call(&app, "alice", "POST", "/api/diary", heat("2026-01-02", None)).await.0, 502);
        sqlx::query("INSERT INTO titles (kind, tmdb_id, title, original_title) VALUES ('film', 949, 'Heat', 'Heat')")
            .execute(&movies.kit.db)
            .await
            .unwrap();
        assert_eq!(call(&app, "alice", "POST", "/api/diary", heat("2026-01-02", None)).await.0, 201);
        let (status, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!((status, &list[0]["title"]), (200, &json!("Heat")));
    }
}
