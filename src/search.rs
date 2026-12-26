//! Suche bei TMDB, ergänzt um die Angabe, was der Nutzer schon gesehen oder vorgemerkt hat.

use std::collections::HashSet;

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};

use crate::{
    own,
    tmdb::{Kind, Title},
    Movies,
};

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
    #[serde(flatten)]
    title: Title,
    seen: bool,
    watchlist: bool,
}

#[derive(Serialize)]
struct Hits {
    results: Vec<Hit>,
    more: bool,
    /// Warum nur eigene Titel dabei sind.
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

async fn search(State(app): State<Movies>, user: CurrentUser, Query(params): Query<Params>) -> AppResult<Json<Hits>> {
    let q = params.q.trim();
    if q.is_empty() || q.chars().count() > 200 {
        return Err(AppError::bad("Der Suchbegriff braucht 1 bis 200 Zeichen."));
    }
    let page = params.page.unwrap_or(1).clamp(1, 500);
    let (mut titles, others) = if page == 1 { own::search(&app, &user, q).await? } else { Default::default() };
    let (more, problem) = match app.tmdb.search(q, page).await {
        Ok(found) => {
            titles.extend(found.titles);
            titles.extend(others);
            (found.more, None)
        }
        // Eigenes findet man auch ohne TMDB.
        Err(err) if titles.len() + others.len() > 0 => {
            titles.extend(others);
            (false, Some(err.to_string()))
        }
        Err(err) => return Err(err),
    };
    let seen = marked(
        &app,
        &user,
        "SELECT DISTINCT t.kind, t.tmdb_id FROM viewings v JOIN titles t ON t.id = v.title_id WHERE v.user_id = ? AND v.deleted_at IS NULL",
    )
    .await?;
    let watchlist = marked(
        &app,
        &user,
        "SELECT t.kind, t.tmdb_id FROM watchlist w JOIN titles t ON t.id = w.title_id WHERE w.user_id = ? AND w.deleted_at IS NULL",
    )
    .await?;
    let hit = |title: Title| {
        let key = (title.kind, title.tmdb_id);
        Hit { seen: seen.contains(&key), watchlist: watchlist.contains(&key), title }
    };
    Ok(Json(Hits { more, problem, results: titles.into_iter().map(hit).collect() }))
}

async fn marked(app: &Movies, user: &CurrentUser, sql: &'static str) -> AppResult<HashSet<(Kind, i64)>> {
    let rows: Vec<(Kind, i64)> = sqlx::query_as(sql).bind(user.id).fetch_all(&app.kit.db).await?;
    Ok(rows.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::json;

    use crate::testing::{app, app_with, UNREACHABLE};

    #[tokio::test]
    async fn suche_zeigt_nur_die_eigenen_sichtungen() {
        let (_, app) = app("suche").await;
        let body = json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02" });
        assert_eq!(call(&app, "alice", "POST", "/api/diary", Some(body)).await.0, 201);

        let (status, found) = call(&app, "alice", "GET", "/api/search?q=heat", None).await;
        assert_eq!(status, 200);
        assert_eq!(found["more"], true);
        assert_eq!(
            found["results"][0],
            json!({ "kind": "film", "tmdb_id": 949, "title": "Heat", "original_title": "Heat", "year": 1995, "poster": "/heat.jpg",
                "tmdb_rating": 7.9, "tmdb_votes": 7000, "seasons": null, "runtime": null, "seen": true, "watchlist": false })
        );
        assert_eq!(found["results"][1]["year"], json!(null));
        // Filme und Serien kommen aus zwei Abfragen.
        assert_eq!(found["results"].as_array().unwrap().len(), 3);
        assert_eq!(found["results"][2]["kind"], "serie");

        let (_, found) = call(&app, "bob", "GET", "/api/search?q=heat", None).await;
        assert_eq!(found["results"][0]["seen"], false);
        call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await;
        for (user, expected) in [("alice", true), ("bob", false)] {
            let (_, found) = call(&app, user, "GET", "/api/search?q=heat", None).await;
            assert_eq!(found["results"][2]["watchlist"], expected);
        }
        let (_, found) = call(&app, "bob", "GET", "/api/search?q=heat&page=2", None).await;
        assert_eq!(found["more"], false);
    }

    /// Es gibt viele Titel namens „Obsession“, der gesuchte heißt auf Deutsch auch noch anders.
    #[tokio::test]
    async fn gleiche_namen_stehen_vorn_und_das_jahr_grenzt_ein() {
        let (_, app) = app("suche-obsession").await;
        for (query, expected) in [("obsession", vec![4, 5, 3, 2]), ("obsession%202026", vec![4]), ("obsession%20(2026)", vec![4])] {
            let (status, found) = call(&app, "alice", "GET", &format!("/api/search?q={query}"), None).await;
            assert_eq!(status, 200);
            let ids: Vec<i64> = found["results"].as_array().unwrap().iter().map(|hit| hit["tmdb_id"].as_i64().unwrap()).collect();
            assert_eq!(ids, expected, "{query}");
        }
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
