//! Stand bei Angefangenem: Staffel, Folge und Minute einer Serie, Minute eines Films. Nur ein Merkzettel an der Zeile
//! der Watchlist, kein Eintrag im Tagebuch. Was davon noch gilt, sagt die Sicht `positions`.

use axum::{extract::State, http::StatusCode, routing::put, Json, Router};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::Deserialize;

use crate::{corrections, diary::found, titles, tmdb::Kind, together, Movies};

pub fn routes(app: Movies) -> Router {
    Router::new().route("/watchlist/position", put(save).delete(clear)).with_state(app)
}

#[derive(Deserialize)]
struct TitleKey {
    kind: Kind,
    tmdb_id: i64,
}

#[derive(Deserialize)]
struct Position {
    #[serde(flatten)]
    title: TitleKey,
    season: Option<i64>,
    episode: Option<i64>,
    minute: Option<i64>,
    /// Wer dabei war und den Stand angeboten bekommt, siehe `together`. Ohne Angabe bleibt die letzte Auswahl.
    with: Option<Vec<i64>>,
}

impl Position {
    fn check(&self) -> AppResult<()> {
        let fits = |n: Option<i64>, max: i64| n.is_none_or(|n| (1..=max).contains(&n));
        match self.title.kind {
            Kind::Film if self.season.is_some() || self.episode.is_some() => return Err(AppError::bad("Staffeln und Folgen gibt es nur bei Serien.")),
            Kind::Film if self.minute.is_none() => return Err(AppError::bad("Gib die Minute an.")),
            Kind::Serie if self.season.is_none() || self.episode.is_none() => return Err(AppError::bad("Gib Staffel und Folge an.")),
            _ => {}
        }
        if !fits(self.season, 999) || !fits(self.episode, 9999) || !fits(self.minute, 999) {
            return Err(AppError::bad("Diesen Stand gibt es nicht."));
        }
        Ok(())
    }
}

/// Merkt den Stand. Der Titel gilt damit als angefangen, Pausiertes bleibt pausiert.
async fn save(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Position>) -> AppResult<StatusCode> {
    input.check()?;
    let title_id = titles::title_id(&app, &user, input.title.kind, input.title.tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    corrections::forget_removal(&mut tx, &user, title_id).await?;
    sqlx::query(
        "INSERT INTO watchlist (user_id, title_id, started_at, at_season, at_episode, at_minute, at_viewing)
         VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), ?3, ?4, ?5, (SELECT COALESCE(MAX(id), 0) FROM viewings))
         ON CONFLICT (user_id, title_id) DO UPDATE SET deleted_at = NULL,
            created_at = CASE WHEN deleted_at IS NULL THEN created_at ELSE excluded.created_at END,
            started_at = CASE WHEN deleted_at IS NULL THEN COALESCE(started_at, excluded.started_at) ELSE excluded.started_at END,
            state = CASE WHEN deleted_at IS NULL THEN state END,
            at_season = excluded.at_season, at_episode = excluded.at_episode, at_minute = excluded.at_minute, at_viewing = excluded.at_viewing",
    )
    .bind(user.id)
    .bind(title_id)
    .bind(input.season)
    .bind(input.episode)
    .bind(input.minute)
    .execute(&mut *tx)
    .await?;
    together::answer_positions(&mut tx, &user, title_id).await?;
    if let Some(with) = &input.with {
        together::offer_position(&mut tx, &user, title_id, with, together::Position { season: input.season, episode: input.episode, minute: input.minute }).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Vergisst nur den Stand, angefangen bleibt der Titel. Auch anderen wird er nicht mehr angeboten.
async fn clear(State(app): State<Movies>, user: CurrentUser, Json(title): Json<TitleKey>) -> AppResult<StatusCode> {
    let mut tx = begin_write(&app.kit.db).await?;
    let done = sqlx::query(
        "UPDATE watchlist SET at_season = NULL, at_episode = NULL, at_minute = NULL, at_viewing = NULL
         WHERE user_id = ? AND deleted_at IS NULL AND title_id = (SELECT id FROM titles WHERE kind = ? AND tmdb_id = ?)",
    )
    .bind(user.id)
    .bind(title.kind)
    .bind(title.tmdb_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM together WHERE from_id = ? AND viewing_id IS NULL AND title_id = (SELECT id FROM titles WHERE kind = ? AND tmdb_id = ?)")
        .bind(user.id)
        .bind(title.kind)
        .bind(title.tmdb_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    found(done.rows_affected())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    const PATH: &str = "/api/watchlist/position";

    fn film(minute: Value) -> Option<Value> {
        Some(json!({ "kind": "film", "tmdb_id": 949, "minute": minute }))
    }

    fn show(season: i64, episode: i64, minute: Value) -> Option<Value> {
        Some(json!({ "kind": "serie", "tmdb_id": 1396, "season": season, "episode": episode, "minute": minute }))
    }

    /// Stand laut Titelseite. Die Watchlist muss dasselbe sagen.
    async fn at(app: &Router, user: &str, title: &str) -> Value {
        let pick = |v: &Value| json!([v["at_season"], v["at_episode"], v["at_minute"]]);
        let page = call(app, user, "GET", &format!("/api/titles/{title}"), None).await.1;
        let list = call(app, user, "GET", "/api/watchlist", None).await.1;
        let id = page["tmdb_id"].clone();
        if let Some(item) = list.as_array().unwrap().iter().find(|i| i["tmdb_id"] == id) {
            assert_eq!(pick(item), pick(&page));
        }
        pick(&page)
    }

    async fn log(app: &Router, body: Value) -> Value {
        let (status, entry) = call(app, "alice", "POST", "/api/diary", Some(body)).await;
        assert_eq!(status, 201);
        entry
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremden_stand() {
        let (_, app) = app("stand").await;
        assert_eq!(call(&app, "alice", "PUT", PATH, film(json!(45))).await.0, 204);
        assert_eq!(at(&app, "bob", "film/949").await, json!([null, null, null]));
        assert_eq!(call(&app, "bob", "DELETE", PATH, film(Value::Null)).await.0, 404);
        assert_eq!(call(&app, "bob", "PUT", PATH, film(json!(7))).await.0, 204);
        log(&app, json!({ "kind": "serie", "tmdb_id": 1396, "watched_on": "2026-01-02" })).await;
        assert_eq!(at(&app, "alice", "film/949").await, json!([null, null, 45]));
        assert_eq!(call(&app, "alice", "DELETE", PATH, film(Value::Null)).await.0, 204);
        assert_eq!(at(&app, "alice", "film/949").await, json!([null, null, null]));
        assert_eq!(call(&app, "alice", "GET", "/api/titles/film/949", None).await.1["started"], true);
        assert_eq!(at(&app, "bob", "film/949").await, json!([null, null, 7]));
    }

    #[tokio::test]
    async fn unmoegliches_wird_abgelehnt() {
        let (_, app) = app("stand-pruefen").await;
        let wrong = [film(Value::Null), film(json!(0)), film(json!(1000)), show(0, 1, Value::Null), show(1, 0, Value::Null), show(1, 1, json!(-1)),
            Some(json!({ "kind": "serie", "tmdb_id": 1396, "minute": 5 })), Some(json!({ "kind": "film", "tmdb_id": 949, "season": 1, "minute": 5 }))];
        for body in wrong {
            assert_eq!(call(&app, "alice", "PUT", PATH, body.clone()).await.0, 400, "{body:?}");
        }
        assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1, json!([]));
    }

    #[tokio::test]
    async fn gilt_bis_die_staffel_gesehen_ist() {
        let (_, app) = app("stand-serie").await;
        let season = |n: Value| json!({ "kind": "serie", "tmdb_id": 1396, "season": n, "watched_on": "2026-01-02" });
        let none = json!([null, null, null]);
        // Früher Gesehenes stört nicht, man kann ja noch einmal schauen.
        log(&app, season(json!(2))).await;
        assert_eq!(call(&app, "alice", "PUT", PATH, show(2, 5, json!(23))).await.0, 204);
        assert_eq!(at(&app, "alice", "serie/1396").await, json!([2, 5, 23]));
        log(&app, season(json!(1))).await;
        assert_eq!(at(&app, "alice", "serie/1396").await, json!([2, 5, 23]));

        let entry = log(&app, season(json!(2))).await;
        assert_eq!(at(&app, "alice", "serie/1396").await, none);
        // „Rückgängig“ bringt ihn zurück.
        call(&app, "alice", "DELETE", &format!("/api/diary/{}", entry["id"]), None).await;
        assert_eq!(at(&app, "alice", "serie/1396").await, json!([2, 5, 23]));

        // Pausiert bleibt pausiert, und nur Vorgemerktes hat keinen Stand.
        let change = async |extra: Value| {
            let mut body = json!({ "kind": "serie", "tmdb_id": 1396 });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            call(&app, "alice", "POST", "/api/watchlist", Some(body)).await.1["id"].clone()
        };
        change(json!({ "state": "pausiert" })).await;
        call(&app, "alice", "PUT", PATH, show(2, 6, Value::Null)).await;
        assert_eq!(at(&app, "alice", "serie/1396").await, json!([2, 6, null]));
        assert_eq!(call(&app, "alice", "GET", "/api/titles/serie/1396", None).await.1["state"], "pausiert");
        change(json!({ "started": false })).await;
        assert_eq!(at(&app, "alice", "serie/1396").await, none);
        // Aus Versehen getippt: Der Stand ist noch da.
        let id = change(json!({ "started": true })).await;
        assert_eq!(at(&app, "alice", "serie/1396").await, json!([2, 6, null]));

        // Entfernt und später neu angefangen, geht es von vorn los.
        call(&app, "alice", "DELETE", &format!("/api/watchlist/{id}"), None).await;
        change(json!({ "started": true })).await;
        assert_eq!(at(&app, "alice", "serie/1396").await, none);
    }

    #[tokio::test]
    async fn gesehener_film_verliert_den_stand() {
        let (_, app) = app("stand-film").await;
        call(&app, "alice", "PUT", PATH, film(json!(45))).await;
        let entry = log(&app, json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02" })).await;
        assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1, json!([]));
        call(&app, "alice", "DELETE", &format!("/api/diary/{}", entry["id"]), None).await;
        call(&app, "alice", "POST", &format!("/api/watchlist/{}/restore", entry["watchlist_id"]), None).await;
        assert_eq!(at(&app, "alice", "film/949").await, json!([null, null, 45]));
    }
}
