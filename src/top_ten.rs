//! Top 10 des Jahres: je Nutzer, Jahr und Art bis zu zehn Titel, die in diesem Jahr im Tagebuch stehen.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::{tmdb::Kind, Movies};

const MAX: usize = 10;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/top-ten", get(list)).route("/top-ten/{year}/{kind}", put(replace)).with_state(app)
}

/// Titel und Plakat kennt der Browser schon aus dem Tagebuch.
#[derive(Serialize, sqlx::FromRow)]
struct Place {
    year: i64,
    kind: Kind,
    tmdb_id: i64,
}

#[derive(Deserialize)]
struct Choice {
    /// Die ganze Auswahl in der gewünschten Reihenfolge.
    tmdb_ids: Vec<i64>,
}

/// Verschwindet die Sichtung, verschwindet auch der Platz. Kommt sie zurück, ist er wieder da.
async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Place>>> {
    let rows = sqlx::query_as(
        "SELECT p.year, t.kind, t.tmdb_id FROM top_ten p JOIN titles t ON t.id = p.title_id
         WHERE p.user_id = ?1 AND EXISTS (SELECT 1 FROM viewings v WHERE v.user_id = ?1 AND v.title_id = p.title_id AND v.deleted_at IS NULL
            AND CAST(substr(v.watched_on, 1, 4) AS INTEGER) = p.year)
         ORDER BY p.year DESC, t.kind, p.position",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

/// Ersetzt die Auswahl eines Jahres und einer Art. „Rückgängig“ schickt einfach die alte noch einmal.
async fn replace(State(app): State<Movies>, user: CurrentUser, Path((year, kind)): Path<(i64, Kind)>, Json(input): Json<Choice>) -> AppResult<StatusCode> {
    let ids = input.tmdb_ids;
    if ids.len() > MAX {
        return Err(AppError::bad("Es gibt nur zehn Plätze."));
    }
    if ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id)) {
        return Err(AppError::bad("Dieser Titel ist schon dabei."));
    }
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM top_ten WHERE user_id = ? AND year = ? AND title_id IN (SELECT id FROM titles WHERE kind = ?)")
        .bind(user.id)
        .bind(year)
        .bind(kind)
        .execute(&mut *tx)
        .await?;
    for (position, tmdb_id) in (1_i64..).zip(ids) {
        let done = sqlx::query(
            "INSERT INTO top_ten (user_id, year, title_id, position)
             SELECT ?1, ?2, t.id, ?3 FROM titles t WHERE t.kind = ?4 AND t.tmdb_id = ?5 AND EXISTS (SELECT 1 FROM viewings v
                WHERE v.user_id = ?1 AND v.title_id = t.id AND v.deleted_at IS NULL AND CAST(substr(v.watched_on, 1, 4) AS INTEGER) = ?2)",
        )
        .bind(user.id)
        .bind(year)
        .bind(position)
        .bind(kind)
        .bind(tmdb_id)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Err(AppError::bad("Dieser Titel steht in dem Jahr nicht in deinem Tagebuch."));
        }
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// „Falscher Titel?“: Der richtige übernimmt die Plätze. Die alten bleiben unsichtbar stehen, für „Rückgängig“.
pub async fn hand_over(db: &mut SqliteConnection, user: &CurrentUser, from: i64, to: i64) -> AppResult<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO top_ten (user_id, year, title_id, position)
         SELECT p.user_id, p.year, n.id, p.position FROM top_ten p JOIN titles o ON o.id = p.title_id JOIN titles n ON n.id = ?3 AND n.kind = o.kind
         WHERE p.user_id = ?1 AND p.title_id = ?2",
    )
    .bind(user.id)
    .bind(from)
    .bind(to)
    .execute(db)
    .await?;
    Ok(())
}

/// Nimmt die übernommenen Plätze wieder weg. Was der andere Titel schon selbst hatte, steht auf einem anderen Platz und bleibt.
pub async fn take_back(db: &mut SqliteConnection, user: &CurrentUser, from: i64, to: Option<i64>) -> AppResult<()> {
    sqlx::query(
        "DELETE FROM top_ten WHERE user_id = ?1 AND title_id = ?3
            AND EXISTS (SELECT 1 FROM top_ten p WHERE p.user_id = ?1 AND p.title_id = ?2 AND p.year = top_ten.year AND p.position = top_ten.position)",
    )
    .bind(user.id)
    .bind(from)
    .bind(to)
    .execute(db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::{testing::app, Movies};

    async fn log(app: &Router, user: &str, kind: &str, tmdb_id: i64, day: &str) -> Value {
        let (status, saved) = call(app, user, "POST", "/api/diary", Some(json!({ "kind": kind, "tmdb_id": tmdb_id, "watched_on": day }))).await;
        assert_eq!(status, 201);
        saved["id"].clone()
    }

    async fn choose(app: &Router, user: &str, path: &str, ids: &[i64]) -> u16 {
        call(app, user, "PUT", &format!("/api/top-ten/{path}"), Some(json!({ "tmdb_ids": ids }))).await.0
    }

    async fn places(app: &Router, user: &str) -> Vec<(i64, i64)> {
        let (_, list) = call(app, user, "GET", "/api/top-ten", None).await;
        list.as_array().unwrap().iter().map(|p| (p["year"].as_i64().unwrap(), p["tmdb_id"].as_i64().unwrap())).collect()
    }

    async fn add_films(movies: &Movies, ids: std::ops::RangeInclusive<i64>) {
        for id in ids {
            sqlx::query("INSERT INTO titles (kind, tmdb_id, title, original_title) VALUES ('film', ?1, 'Film ' || ?1, '')").bind(id).execute(&movies.kit.db).await.unwrap();
        }
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("top-ten").await;
        log(&app, "alice", "film", 949, "2026-01-02").await;
        log(&app, "alice", "serie", 1396, "2026-01-02").await;
        assert_eq!(choose(&app, "alice", "2026/film", &[949]).await, 204);
        assert_eq!(choose(&app, "alice", "2026/serie", &[1396]).await, 204);
        assert!(places(&app, "bob").await.is_empty());
        // Es zählt nur das eigene Tagebuch.
        assert_eq!(choose(&app, "bob", "2026/film", &[949]).await, 400);
        log(&app, "bob", "film", 949, "2026-01-02").await;
        assert_eq!(choose(&app, "bob", "2026/film", &[949]).await, 204);
        assert_eq!(choose(&app, "bob", "2026/film", &[]).await, 204);
        assert_eq!(choose(&app, "bob", "2026/serie", &[]).await, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 949), (2026, 1396)]);
    }

    #[tokio::test]
    async fn hoechstens_zehn_aus_diesem_jahr_in_eigener_reihenfolge() {
        let (movies, app) = app("top-ten-plaetze").await;
        add_films(&movies, 1..=11).await;
        for id in 1..=11 {
            log(&app, "alice", "film", id, "2026-01-02").await;
        }
        log(&app, "alice", "film", 1, "2025-01-02").await;
        let ten = [10, 1, 9, 2, 8, 3, 7, 4, 6, 5];
        assert_eq!(choose(&app, "alice", "2026/film", &ten).await, 204);
        assert_eq!(choose(&app, "alice", "2025/film", &[1]).await, 204);
        let expected: Vec<(i64, i64)> = ten.iter().map(|id| (2026, *id)).chain([(2025, 1)]).collect();
        assert_eq!(places(&app, "alice").await, expected);
        for (path, ids) in [("2026/film", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11][..]), ("2026/film", &[1, 1]), ("2025/film", &[1, 2]), ("2026/serie", &[1]), ("2026/film", &[1, 777])] {
            assert_eq!(choose(&app, "alice", path, ids).await, 400, "{path} {ids:?}");
        }
        assert_eq!(places(&app, "alice").await, expected);
    }

    #[tokio::test]
    async fn platz_haengt_an_der_sichtung() {
        let (_, app) = app("top-ten-sichtung").await;
        let id = log(&app, "alice", "film", 949, "2026-01-02").await;
        assert_eq!(choose(&app, "alice", "2026/film", &[949]).await, 204);
        assert_eq!(call(&app, "alice", "PUT", &format!("/api/diary/{id}"), Some(json!({ "watched_on": "2025-01-02" }))).await.0, 204);
        assert!(places(&app, "alice").await.is_empty());
        assert_eq!(call(&app, "alice", "PUT", &format!("/api/diary/{id}"), Some(json!({ "watched_on": "2026-01-03" }))).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 949)]);
        assert_eq!(call(&app, "alice", "DELETE", &format!("/api/diary/{id}"), None).await.0, 204);
        assert!(places(&app, "alice").await.is_empty());
        assert_eq!(call(&app, "alice", "POST", &format!("/api/diary/{id}/restore"), None).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 949)]);
    }

    #[tokio::test]
    async fn richtiger_titel_uebernimmt_den_platz() {
        let (_, app) = app("top-ten-korrektur").await;
        let mine = "/api/titles/film/949/mine";
        let restore = format!("{mine}/restore");
        log(&app, "alice", "film", 949, "2026-01-02").await;
        assert_eq!(choose(&app, "alice", "2026/film", &[949]).await, 204);
        assert_eq!(call(&app, "alice", "PUT", mine, Some(json!({ "kind": "film", "tmdb_id": 950 }))).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 950)]);
        assert_eq!(call(&app, "alice", "POST", &restore, None).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 949)]);

        // Aus einem Film wird eine Serie: Der Platz bei den Filmen fällt weg.
        assert_eq!(call(&app, "alice", "PUT", mine, Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await.0, 204);
        assert!(places(&app, "alice").await.is_empty());
        assert_eq!(call(&app, "alice", "POST", &restore, None).await.0, 204);

        // Steht der richtige schon in der Liste, behält er seinen Platz, auch nach „Rückgängig“.
        log(&app, "alice", "film", 950, "2026-01-02").await;
        assert_eq!(choose(&app, "alice", "2026/film", &[949, 950]).await, 204);
        assert_eq!(call(&app, "alice", "PUT", mine, Some(json!({ "kind": "film", "tmdb_id": 950 }))).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 950)]);
        assert_eq!(call(&app, "alice", "POST", &restore, None).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 949), (2026, 950)]);
        assert_eq!(call(&app, "alice", "DELETE", mine, None).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 950)]);
        assert_eq!(call(&app, "alice", "POST", &restore, None).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2026, 949), (2026, 950)]);
    }
}
