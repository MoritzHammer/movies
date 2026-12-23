//! Filmsuche bei TMDB, ergänzt um die Angabe, was der Nutzer schon gesehen hat.

use std::collections::HashSet;

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};

use crate::Movies;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/search", get(search)).with_state(app)
}

#[derive(Deserialize)]
struct Params {
    q: String,
    page: Option<u32>,
}

#[derive(Serialize)]
struct Hit {
    tmdb_id: i64,
    title: String,
    original_title: String,
    year: Option<i64>,
    poster: Option<String>,
    seen: bool,
}

#[derive(Serialize)]
struct Hits {
    results: Vec<Hit>,
    more: bool,
}

async fn search(State(app): State<Movies>, user: CurrentUser, Query(params): Query<Params>) -> AppResult<Json<Hits>> {
    let q = params.q.trim();
    if q.is_empty() || q.chars().count() > 200 {
        return Err(AppError::bad("Der Suchbegriff braucht 1 bis 200 Zeichen."));
    }
    // TMDB liefert höchstens 500 Seiten.
    let found = app.tmdb.search(q, params.page.unwrap_or(1).clamp(1, 500)).await?;
    let seen: HashSet<i64> = sqlx::query_scalar(
        "SELECT DISTINCT t.tmdb_id FROM viewings v JOIN titles t ON t.id = v.title_id
         WHERE v.user_id = ? AND v.deleted_at IS NULL AND t.kind = 'film'",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?
    .into_iter()
    .collect();
    Ok(Json(Hits {
        more: found.page < found.total_pages.min(500),
        results: found
            .results
            .into_iter()
            .map(|film| Hit {
                seen: seen.contains(&film.id),
                year: film.year(),
                tmdb_id: film.id,
                title: film.title,
                original_title: film.original_title,
                poster: film.poster_path,
            })
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::json;

    use crate::testing::{app, app_with, UNREACHABLE};

    #[tokio::test]
    async fn suche_zeigt_nur_die_eigenen_sichtungen() {
        let (_, app) = app("suche").await;
        let body = json!({ "tmdb_id": 949, "watched_on": "2026-01-02" });
        assert_eq!(call(&app, "alice", "POST", "/api/diary", Some(body)).await.0, 201);

        let (status, found) = call(&app, "alice", "GET", "/api/search?q=heat", None).await;
        assert_eq!(status, 200);
        assert_eq!(found["more"], true);
        assert_eq!(found["results"][0], json!({ "tmdb_id": 949, "title": "Heat", "original_title": "Heat", "year": 1995, "poster": "/heat.jpg", "seen": true }));
        assert_eq!(found["results"][1]["year"], json!(null));

        let (_, found) = call(&app, "bob", "GET", "/api/search?q=heat", None).await;
        assert_eq!(found["results"][0]["seen"], false);
        let (_, found) = call(&app, "bob", "GET", "/api/search?q=heat&page=2", None).await;
        assert_eq!(found["more"], false);
    }

    #[tokio::test]
    async fn leere_suche_und_ausfall_werden_gemeldet() {
        let (_, app) = app_with("suche-ausfall", UNREACHABLE.into()).await;
        assert_eq!(call(&app, "alice", "GET", "/api/search?q=%20", None).await.0, 400);
        let (status, body) = call(&app, "alice", "GET", "/api/search?q=heat", None).await;
        assert_eq!(status, 502);
        assert!(body["message"].as_str().unwrap().contains("nicht erreichbar"));
    }
}
