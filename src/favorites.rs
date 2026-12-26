//! Lieblingsfilme und Lieblingsserien: je Nutzer höchstens vier, in eigener Reihenfolge.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::Deserialize;

use crate::{
    titles,
    tmdb::{Kind, Title},
    Movies,
};

const MAX: usize = 4;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/favorites", get(list)).route("/favorites/{kind}", put(replace)).with_state(app)
}

#[derive(Deserialize)]
struct Choice {
    /// Die ganze Auswahl in der gewünschten Reihenfolge.
    tmdb_ids: Vec<i64>,
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Title>>> {
    let rows = sqlx::query_as(
        "SELECT t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime
         FROM favorites f JOIN titles t ON t.id = f.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = f.user_id
         WHERE f.user_id = ? ORDER BY t.kind, f.position",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

/// Ersetzt die Auswahl einer Art. „Rückgängig“ schickt einfach die alte noch einmal.
async fn replace(State(app): State<Movies>, user: CurrentUser, Path(kind): Path<Kind>, Json(input): Json<Choice>) -> AppResult<StatusCode> {
    let ids = input.tmdb_ids;
    if ids.len() > MAX {
        return Err(AppError::bad("Es gibt nur vier Plätze."));
    }
    if ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id)) {
        return Err(AppError::bad("Dieser Titel ist schon dabei."));
    }
    // Vor der Transaktion, denn Unbekanntes kommt erst von TMDB.
    let mut title_ids = Vec::with_capacity(MAX);
    for tmdb_id in ids {
        title_ids.push(titles::title_id(&app, &user, kind, tmdb_id).await?);
    }
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM favorites WHERE user_id = ? AND title_id IN (SELECT id FROM titles WHERE kind = ?)")
        .bind(user.id)
        .bind(kind)
        .execute(&mut *tx)
        .await?;
    for (position, title_id) in (1_i64..).zip(title_ids) {
        sqlx::query("INSERT INTO favorites (user_id, title_id, position) VALUES (?, ?, ?)")
            .bind(user.id)
            .bind(title_id)
            .bind(position)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::json;

    use crate::testing::app;

    async fn choose(app: &Router, user: &str, kind: &str, ids: &[i64]) -> u16 {
        call(app, user, "PUT", &format!("/api/favorites/{kind}"), Some(json!({ "tmdb_ids": ids }))).await.0
    }

    async fn titles(app: &Router, user: &str) -> Vec<String> {
        let (_, list) = call(app, user, "GET", "/api/favorites", None).await;
        list.as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap().to_string()).collect()
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("lieblinge").await;
        assert_eq!(choose(&app, "alice", "film", &[949]).await, 204);
        assert_eq!(choose(&app, "alice", "serie", &[1396]).await, 204);
        assert!(titles(&app, "bob").await.is_empty());
        assert_eq!(choose(&app, "bob", "film", &[949]).await, 204);
        assert_eq!(choose(&app, "bob", "film", &[]).await, 204);
        assert_eq!(titles(&app, "alice").await, ["Heat", "Breaking Bad"]);

        // Ein selbst gewähltes Plakat gilt auch hier, aber nur für den eigenen Nutzer.
        assert_eq!(choose(&app, "bob", "film", &[949]).await, 204);
        call(&app, "alice", "PUT", "/api/titles/film/949/poster", Some(json!({ "path": "/heat-2.jpg" }))).await;
        for (user, poster) in [("alice", "/heat-2.jpg"), ("bob", "/heat.jpg")] {
            assert_eq!(call(&app, user, "GET", "/api/favorites", None).await.1[0]["poster"], poster);
        }
    }

    #[tokio::test]
    async fn hoechstens_vier_in_eigener_reihenfolge() {
        let (movies, app) = app("lieblinge-plaetze").await;
        for id in 1..=5 {
            sqlx::query("INSERT INTO titles (kind, tmdb_id, title, original_title) VALUES ('film', ?1, 'Film ' || ?1, '')").bind(id).execute(&movies.kit.db).await.unwrap();
        }
        assert_eq!(choose(&app, "alice", "film", &[3, 1, 4, 2]).await, 204);
        assert_eq!(titles(&app, "alice").await, ["Film 3", "Film 1", "Film 4", "Film 2"]);
        assert_eq!(choose(&app, "alice", "film", &[1, 2, 3, 4, 5]).await, 400);
        assert_eq!(choose(&app, "alice", "film", &[1, 1]).await, 400);
        assert_eq!(choose(&app, "alice", "film", &[1, 777]).await, 404);
        assert_eq!(titles(&app, "alice").await, ["Film 3", "Film 1", "Film 4", "Film 2"]);
        assert_eq!(choose(&app, "alice", "film", &[2, 3]).await, 204);
        assert_eq!(titles(&app, "alice").await, ["Film 2", "Film 3"]);
    }
}
