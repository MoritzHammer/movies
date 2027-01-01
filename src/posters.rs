//! Plakate: Auswahl je Nutzer und das Bild selbst für „Teilen“.

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{get, put},
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser};
use serde::Deserialize;

use crate::{
    titles,
    tmdb::{is_image_path, Kind},
    Movies,
};

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/titles/{kind}/{tmdb_id}/posters", get(list))
        .route("/titles/{kind}/{tmdb_id}/poster", put(choose))
        .route("/diary/{id}/poster", get(image))
        .route("/favorites/{kind}/{tmdb_id}/poster", get(favorite_image))
        .with_state(app)
}

#[derive(Deserialize)]
struct Choice {
    /// Ohne Angabe gilt wieder das Plakat, das TMDB vorschlägt.
    path: Option<String>,
}

async fn list(State(app): State<Movies>, _: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<Json<Vec<String>>> {
    Ok(Json(app.tmdb.posters(kind, tmdb_id).await?))
}

async fn choose(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>, Json(input): Json<Choice>) -> AppResult<StatusCode> {
    let title_id = titles::title_id(&app, &user, kind, tmdb_id).await?;
    match input.path {
        Some(path) if !is_image_path(&path) => return Err(AppError::bad("Dieses Plakat gibt es nicht.")),
        Some(path) => {
            sqlx::query("INSERT INTO poster_choices (user_id, title_id, path) VALUES (?, ?, ?) ON CONFLICT (user_id, title_id) DO UPDATE SET path = excluded.path")
                .bind(user.id)
                .bind(title_id)
                .bind(path)
                .execute(&app.kit.db)
                .await?
        }
        None => sqlx::query("DELETE FROM poster_choices WHERE user_id = ? AND title_id = ?").bind(user.id).bind(title_id).execute(&app.kit.db).await?,
    };
    Ok(StatusCode::NO_CONTENT)
}

pub async fn chosen(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<Option<String>> {
    let path = sqlx::query_scalar("SELECT p.path FROM poster_choices p JOIN titles t ON t.id = p.title_id WHERE p.user_id = ? AND t.kind = ? AND t.tmdb_id = ?")
        .bind(user.id)
        .bind(kind)
        .bind(tmdb_id)
        .fetch_optional(&app.kit.db)
        .await?;
    Ok(path)
}

/// Das Plakat eines eigenen Eintrags über den eigenen Server. Fremde Bilder dürfte der Browser nicht in ein neues Bild malen.
async fn image(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<impl IntoResponse> {
    let path: Option<String> = sqlx::query_scalar(
        "SELECT COALESCE(p.path, t.poster) FROM viewings v JOIN titles t ON t.id = v.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = v.user_id
         WHERE v.id = ? AND v.user_id = ? AND v.deleted_at IS NULL",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(&app.kit.db)
    .await?
    .flatten();
    send(&app, path).await
}

/// Dasselbe für einen eigenen Lieblingstitel. Der muss nicht im Tagebuch stehen.
async fn favorite_image(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<impl IntoResponse> {
    let path: Option<String> = sqlx::query_scalar(
        "SELECT COALESCE(p.path, t.poster) FROM favorites f JOIN titles t ON t.id = f.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = f.user_id
         WHERE f.user_id = ? AND t.kind = ? AND t.tmdb_id = ?",
    )
    .bind(user.id)
    .bind(kind)
    .bind(tmdb_id)
    .fetch_optional(&app.kit.db)
    .await?
    .flatten();
    send(&app, path).await
}

async fn send(app: &Movies, path: Option<String>) -> AppResult<impl IntoResponse> {
    let (kind, bytes) = app.tmdb.image("w780", &path.ok_or(AppError::NotFound)?).await?;
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "private, max-age=3600".into())], bytes))
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::json;

    use crate::testing::app;

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn auswahl_gilt_nur_fuer_den_eigenen_nutzer() {
        let (_, app) = app("plakate").await;
        let mut ids = vec![];
        for user in ["alice", "bob"] {
            let body = json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02" });
            ids.push(call(&app, user, "POST", "/api/diary", Some(body)).await.1["id"].clone());
            call(&app, user, "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 949 }))).await;
        }
        let (_, all) = call(&app, "alice", "GET", "/api/titles/film/949/posters", None).await;
        assert_eq!(all, json!(["/heat.jpg", "/heat-2.jpg"]));
        let choose = |path| Some(json!({ "path": path }));
        assert_eq!(call(&app, "alice", "PUT", "/api/titles/film/949/poster", choose(Some("/heat-2.jpg"))).await.0, 204);
        for (user, expected) in [("alice", "/heat-2.jpg"), ("bob", "/heat.jpg")] {
            assert_eq!(call(&app, user, "GET", "/api/diary", None).await.1[0]["poster"], expected);
            assert_eq!(call(&app, user, "GET", "/api/watchlist", None).await.1[0]["poster"], expected);
            assert_eq!(call(&app, user, "GET", "/api/titles/film/949", None).await.1["poster"], expected);
        }
        assert_eq!(call(&app, "alice", "GET", &format!("/api/diary/{}/poster", ids[0]), None).await, (200, json!("/t/p/w780/heat-2.jpg")));
        assert_eq!(call(&app, "bob", "GET", &format!("/api/diary/{}/poster", ids[0]), None).await.0, 404);

        assert_eq!(call(&app, "alice", "PUT", "/api/titles/film/949/poster", choose(None)).await.0, 204);
        assert_eq!(call(&app, "alice", "GET", "/api/diary", None).await.1[0]["poster"], "/heat.jpg");
    }

    /// Zum Teilen: nur die eigenen Lieblingstitel, mit dem selbst gewählten Plakat.
    #[tokio::test]
    async fn plakat_eines_lieblingstitels_nur_fuer_den_eigenen_nutzer() {
        let (_, app) = app("plakat-lieblinge").await;
        let image = "/api/favorites/film/949/poster";
        assert_eq!(call(&app, "alice", "PUT", "/api/favorites/film", Some(json!({ "tmdb_ids": [949] }))).await.0, 204);
        assert_eq!(call(&app, "alice", "GET", image, None).await, (200, json!("/t/p/w780/heat.jpg")));
        assert_eq!(call(&app, "bob", "GET", image, None).await.0, 404);
        assert_eq!(call(&app, "alice", "GET", "/api/favorites/serie/949/poster", None).await.0, 404);
        call(&app, "alice", "PUT", "/api/titles/film/949/poster", Some(json!({ "path": "/heat-2.jpg" }))).await;
        assert_eq!(call(&app, "alice", "GET", image, None).await, (200, json!("/t/p/w780/heat-2.jpg")));
    }

    #[tokio::test]
    async fn fremde_adressen_werden_abgelehnt() {
        let (_, app) = app("plakat-adresse").await;
        for path in ["https://boese.example/a.jpg", "/../x.jpg", "//boese.example/a.jpg", "/a.jpg?x=1", "/a.svg", "/.jpg", ""] {
            assert_eq!(call(&app, "alice", "PUT", "/api/titles/film/949/poster", Some(json!({ "path": path }))).await.0, 400, "{path}");
        }
    }
}
