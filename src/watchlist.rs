//! Watchlist: was der Nutzer noch sehen will. Eine Zeile je Titel.

use axum::{
    extract::{self, Path},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};

use crate::{corrections, diary::found, titles, tmdb::Kind, tmdb::Title, Movies};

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
    /// „Schaue ich gerade“ statt nur vorgemerkt.
    started: bool,
    /// Angefangen, aber pausiert oder abgebrochen.
    state: Option<State>,
    /// Die Staffel nach der letzten eingetragenen, solange es eine gibt.
    next_season: Option<i64>,
    /// Stand bei Angefangenem, siehe `position`.
    at_season: Option<i64>,
    at_episode: Option<i64>,
    at_minute: Option<i64>,
    /// Nur bei Vorgemerktem, siehe `priority`.
    priority: Option<i64>,
    /// Tag, an dem der Titel dazukam oder angefangen wurde.
    added_on: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum State {
    Pausiert,
    Abgebrochen,
}

/// Zeile eines Titels auf der Liste des Nutzers.
#[derive(Debug, Clone, Copy, sqlx::FromRow)]
pub struct Active {
    pub id: i64,
    pub started: bool,
    pub state: Option<State>,
    pub at_season: Option<i64>,
    pub at_episode: Option<i64>,
    pub at_minute: Option<i64>,
    pub priority: Option<i64>,
}

#[derive(Deserialize)]
struct NewItem {
    kind: Kind,
    tmdb_id: i64,
    /// Ohne Angabe bleibt, was schon gilt.
    started: Option<bool>,
    /// Pausiert oder abgebrochen. Damit gilt die Serie auch als angefangen.
    state: Option<State>,
}

async fn list(extract::State(app): extract::State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Item>>> {
    let rows = sqlx::query_as(
        "SELECT w.id, t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime, t.genres, w.started_at IS NOT NULL AS started, w.state,
            (SELECT MAX(v.season) + 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = w.user_id AND v.deleted_at IS NULL
                HAVING MAX(v.season) < t.seasons) AS next_season,
            at.at_season, at.at_episode, at.at_minute, CASE WHEN w.started_at IS NULL THEN w.priority END AS priority,
            date(COALESCE(w.started_at, w.created_at)) AS added_on
         FROM watchlist w JOIN titles t ON t.id = w.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = w.user_id
         LEFT JOIN positions at ON at.watchlist_id = w.id
         WHERE w.user_id = ? AND w.deleted_at IS NULL ORDER BY w.created_at DESC, w.id DESC",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

/// Steht der Titel schon auf der Liste, bleibt er an seinem Platz. Mit started wechselt er zwischen
/// „vorgemerkt“ und „Schaue ich gerade“.
async fn add(extract::State(app): extract::State<Movies>, user: CurrentUser, Json(input): Json<NewItem>) -> AppResult<(StatusCode, Json<serde_json::Value>)> {
    let started = if input.state.is_some() { Some(true) } else { input.started };
    if input.kind == Kind::Film && input.state.is_some() {
        return Err(AppError::bad("Pausieren und Abbrechen gibt es nur bei Serien."));
    }
    let title_id = titles::title_id(&app, &user, input.kind, input.tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    corrections::forget_removal(&mut tx, &user, title_id).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO watchlist (user_id, title_id, started_at, state) VALUES (?1, ?2, CASE WHEN ?3 THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END, ?4)
         ON CONFLICT (user_id, title_id) DO UPDATE SET deleted_at = NULL,
            created_at = CASE WHEN deleted_at IS NULL THEN created_at ELSE excluded.created_at END,
            started_at = CASE WHEN deleted_at IS NULL AND COALESCE(?3, TRUE) THEN COALESCE(started_at, excluded.started_at) ELSE excluded.started_at END,
            state = CASE WHEN deleted_at IS NULL AND ?3 IS NULL THEN state ELSE excluded.state END,
            at_season = CASE WHEN deleted_at IS NULL THEN at_season END, at_episode = CASE WHEN deleted_at IS NULL THEN at_episode END,
            at_minute = CASE WHEN deleted_at IS NULL THEN at_minute END
         RETURNING id",
    )
    .bind(user.id)
    .bind(title_id)
    .bind(started)
    .bind(input.state)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))))
}

async fn remove(extract::State(app): extract::State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE watchlist SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ? AND deleted_at IS NULL")
        .bind(id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

async fn restore(extract::State(app): extract::State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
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

/// Merkt den Titel vor und gibt die Zeile zurück. Steht er schon darauf, bleibt alles, wie es ist.
pub async fn put_on(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64) -> AppResult<Option<i64>> {
    let id = sqlx::query_scalar(
        "INSERT INTO watchlist (user_id, title_id) VALUES (?, ?)
         ON CONFLICT (user_id, title_id) DO UPDATE SET deleted_at = NULL, created_at = excluded.created_at, started_at = NULL, state = NULL,
            at_season = NULL, at_episode = NULL, at_minute = NULL
            WHERE deleted_at IS NOT NULL
         RETURNING id",
    )
    .bind(user.id)
    .bind(title_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(id)
}

/// Beendet „Schaue ich gerade“ mit der letzten erschienenen Staffel. Nur Vorgemerktes bleibt stehen.
pub async fn finish(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64, season: i64) -> AppResult<Option<i64>> {
    let done: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM watchlist WHERE user_id = ?1 AND title_id = ?2 AND started_at IS NOT NULL)
            AND ?3 >= COALESCE((SELECT MAX(season) FROM title_seasons WHERE title_id = ?2 AND air_date <= date('now')),
                (SELECT seasons FROM titles WHERE id = ?2), ?3 + 1)",
    )
    .bind(user.id)
    .bind(title_id)
    .bind(season)
    .fetch_one(&mut **tx)
    .await?;
    if done { take_off(tx, user, title_id).await } else { Ok(None) }
}

pub async fn active(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<Option<Active>> {
    let row = sqlx::query_as(
        "SELECT w.id, w.started_at IS NOT NULL AS started, w.state, at.at_season, at.at_episode, at.at_minute, CASE WHEN w.started_at IS NULL THEN w.priority END AS priority
         FROM watchlist w JOIN titles t ON t.id = w.title_id LEFT JOIN positions at ON at.watchlist_id = w.id
         WHERE w.user_id = ? AND w.deleted_at IS NULL AND t.kind = ? AND t.tmdb_id = ?",
    )
    .bind(user.id)
    .bind(kind)
    .bind(tmdb_id)
    .fetch_optional(&app.kit.db)
    .await?;
    Ok(row)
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
        assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1[0]["genres"], "Krimi");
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

    #[tokio::test]
    async fn schaue_ich_gerade_bis_zur_letzten_staffel() {
        let (_, app) = app("watchlist-angefangen").await;
        let film = json!({ "kind": "film", "tmdb_id": 949, "state": "pausiert" });
        assert_eq!(call(&app, "alice", "POST", "/api/watchlist", Some(film)).await.0, 400);

        let first = async || call(&app, "alice", "GET", "/api/watchlist", None).await.1[0].clone();
        let id = add(&app, "alice", "serie", 1396).await;
        assert_eq!((&first().await["started"], &first().await["next_season"]), (&json!(false), &Value::Null));
        for (started, expected) in [(json!(true), true), (Value::Null, true), (json!(false), false), (json!(true), true)] {
            let body = json!({ "kind": "serie", "tmdb_id": 1396, "started": started });
            assert_eq!(call(&app, "alice", "POST", "/api/watchlist", Some(body)).await.1["id"], id);
            assert_eq!(first().await["started"], expected);
        }
        assert_eq!(call(&app, "alice", "GET", "/api/titles/serie/1396", None).await.1["started"], true);
        assert_eq!(call(&app, "bob", "GET", "/api/titles/serie/1396", None).await.1["started"], false);

        // Pausiert heißt weiterhin angefangen. Nur „Schaue ich gerade“ oder die Watchlist heben es auf.
        for (change, state) in [(json!({ "state": "pausiert" }), json!("pausiert")), (json!({}), json!("pausiert")), (json!({ "state": "abgebrochen" }), json!("abgebrochen")), (json!({ "started": true }), Value::Null)] {
            let mut body = json!({ "kind": "serie", "tmdb_id": 1396 });
            body.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            call(&app, "alice", "POST", "/api/watchlist", Some(body)).await;
            assert_eq!((&first().await["started"], &first().await["state"]), (&json!(true), &state));
            assert_eq!(call(&app, "alice", "GET", "/api/titles/serie/1396", None).await.1["state"], state);
        }

        let log = async |season: i64| {
            let body = json!({ "kind": "serie", "tmdb_id": 1396, "season": season, "watched_on": "2026-01-02" });
            call(&app, "alice", "POST", "/api/diary", Some(body)).await.1["watchlist_id"].clone()
        };
        assert_eq!(log(1).await, Value::Null);
        assert_eq!(first().await["next_season"], 2);
        // Staffel 5 ist die letzte erschienene. „Rückgängig“ bringt den alten Stand zurück.
        assert_eq!(log(5).await, id);
        assert!(titles(&app, "alice").await.is_empty());
        call(&app, "alice", "POST", &format!("/api/watchlist/{id}/restore"), None).await;
        assert_eq!(first().await["started"], true);

        // Neu hinzugefügt ist sie wieder nur vorgemerkt.
        call(&app, "alice", "DELETE", &format!("/api/watchlist/{id}"), None).await;
        add(&app, "alice", "serie", 1396).await;
        assert_eq!(first().await["started"], false);
    }
}
