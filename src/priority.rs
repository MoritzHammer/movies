//! Priorität von 1 bis 10 nach dem Vorbild der Bibliothek: bei Vorgemerktem, was als Nächstes dran ist, bei Gesehenem,
//! was man bald noch einmal sehen will. Sie gilt nur für den Status, in dem sie vergeben wurde (Sicht `rewatches`).

use axum::{extract::State, http::StatusCode, routing::put, Json, Router};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::Deserialize;
use sqlx::{Sqlite, Transaction};

use crate::{tmdb::Kind, Movies};

pub fn routes(app: Movies) -> Router {
    Router::new().route("/watchlist/priority", put(save)).with_state(app)
}

#[derive(Deserialize)]
struct Priority {
    kind: Kind,
    tmdb_id: i64,
    /// Leer heißt: ohne Priorität.
    priority: Option<i64>,
}

async fn save(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Priority>) -> AppResult<StatusCode> {
    if input.priority.is_some_and(|p| !(1..=10).contains(&p)) {
        return Err(AppError::bad("Die Priorität liegt zwischen 1 und 10."));
    }
    let mut tx = begin_write(&app.kit.db).await?;
    let title_id: i64 = sqlx::query_scalar("SELECT id FROM titles WHERE kind = ? AND tmdb_id = ?")
        .bind(input.kind)
        .bind(input.tmdb_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let started: Option<bool> = sqlx::query_scalar("SELECT started_at IS NOT NULL FROM watchlist WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL")
        .bind(user.id)
        .bind(title_id)
        .fetch_optional(&mut *tx)
        .await?;
    match (started, input.priority) {
        (Some(true), _) => return Err(AppError::bad("Was du gerade schaust, hat keine Priorität.")),
        (Some(false), priority) => {
            sqlx::query("UPDATE watchlist SET priority = ? WHERE user_id = ? AND title_id = ?").bind(priority).bind(user.id).bind(title_id).execute(&mut *tx).await?;
        }
        (None, None) => {
            sqlx::query("DELETE FROM rewatch WHERE user_id = ? AND title_id = ?").bind(user.id).bind(title_id).execute(&mut *tx).await?;
        }
        (None, Some(priority)) => {
            let seen: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM viewings WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL)").bind(user.id).bind(title_id).fetch_one(&mut *tx).await?;
            if !seen {
                return Err(AppError::NotFound);
            }
            sqlx::query("INSERT OR REPLACE INTO rewatch (user_id, title_id, priority, at_viewing) VALUES (?, ?, ?, (SELECT MAX(id) FROM viewings))")
                .bind(user.id)
                .bind(title_id)
                .bind(priority)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Nach „Falscher Titel?“ gilt die Priorität von Gesehenem beim richtigen Titel. Die der Watchlist wandert mit ihrer Zeile.
pub async fn hand_over(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, from: i64, to: i64) -> AppResult<()> {
    sqlx::query("INSERT OR IGNORE INTO rewatch (user_id, title_id, priority, day, at_viewing) SELECT user_id, ?, priority, day, at_viewing FROM rewatch WHERE user_id = ? AND title_id = ?")
        .bind(to)
        .bind(user.id)
        .bind(from)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// „Rückgängig“ dazu. Eine eigene Priorität des anderen Titels bleibt.
pub async fn take_back(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, from: i64, to: Option<i64>) -> AppResult<()> {
    sqlx::query("DELETE FROM rewatch WHERE user_id = ?1 AND title_id = ?2 AND (priority, day, at_viewing) = (SELECT priority, day, at_viewing FROM rewatch WHERE user_id = ?1 AND title_id = ?3)")
        .bind(user.id)
        .bind(to)
        .bind(from)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    async fn set(app: &Router, user: &str, priority: Value) -> u16 {
        call(app, user, "PUT", "/api/watchlist/priority", Some(json!({ "kind": "film", "tmdb_id": 949, "priority": priority }))).await.0
    }

    /// Priorität laut Titelseite. Watchlist oder Tagebuch müssen dasselbe sagen.
    async fn get(app: &Router, user: &str) -> Value {
        let page = call(app, user, "GET", "/api/titles/film/949", None).await.1;
        let path = if page["watchlist_id"].is_null() { "/api/diary" } else { "/api/watchlist" };
        let list = call(app, user, "GET", path, None).await.1;
        if let Some(item) = list.as_array().unwrap().iter().find(|i| i["tmdb_id"] == 949) {
            assert_eq!(item["priority"], page["priority"]);
        }
        page["priority"].clone()
    }

    async fn list(app: &Router, user: &str) -> i64 {
        call(app, user, "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 949 }))).await.1["id"].as_i64().unwrap()
    }

    async fn log(app: &Router, user: &str, day: &str) -> Value {
        call(app, user, "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": day }))).await.1
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_prioritaet() {
        let (_, app) = app("prio").await;
        list(&app, "alice").await;
        assert_eq!(set(&app, "alice", json!(8)).await, 204);
        assert_eq!(set(&app, "bob", json!(3)).await, 404);
        assert_eq!(get(&app, "bob").await, Value::Null);
        log(&app, "bob", "2026-01-02").await;
        assert_eq!(get(&app, "bob").await, Value::Null);
        assert_eq!(set(&app, "bob", json!(3)).await, 204);
        assert_eq!((get(&app, "alice").await, get(&app, "bob").await), (json!(8), json!(3)));

        // Dasselbe bei Gesehenem.
        log(&app, "alice", "2026-01-02").await;
        assert_eq!(get(&app, "alice").await, Value::Null);
        assert_eq!(set(&app, "alice", json!(5)).await, 204);
        assert_eq!(set(&app, "bob", Value::Null).await, 204);
        assert_eq!((get(&app, "alice").await, get(&app, "bob").await), (json!(5), Value::Null));
    }

    #[tokio::test]
    async fn gilt_nur_solange_vorgemerkt() {
        let (_, app) = app("prio-watchlist").await;
        assert_eq!(set(&app, "alice", json!(8)).await, 404);
        let id = list(&app, "alice").await;
        for wrong in [0, 11] {
            assert_eq!(set(&app, "alice", json!(wrong)).await, 400);
        }
        set(&app, "alice", json!(8)).await;
        // Noch einmal vormerken ändert nichts, „Rückgängig“ bringt sie zurück.
        list(&app, "alice").await;
        assert_eq!(get(&app, "alice").await, 8);
        call(&app, "alice", "DELETE", &format!("/api/watchlist/{id}"), None).await;
        call(&app, "alice", "POST", &format!("/api/watchlist/{id}/restore"), None).await;
        assert_eq!(get(&app, "alice").await, 8);

        let start = json!({ "kind": "film", "tmdb_id": 949, "started": true });
        call(&app, "alice", "POST", "/api/watchlist", Some(start)).await;
        assert_eq!(get(&app, "alice").await, Value::Null);
        assert_eq!(set(&app, "alice", json!(2)).await, 400);

        // Entfernt und später neu vorgemerkt, geht es ohne los.
        call(&app, "alice", "DELETE", &format!("/api/watchlist/{id}"), None).await;
        list(&app, "alice").await;
        assert_eq!(get(&app, "alice").await, Value::Null);
    }

    #[tokio::test]
    async fn wieder_schauen_gilt_bis_zur_naechsten_sichtung() {
        let (movies, app) = app("prio-wieder").await;
        let today: String = sqlx::query_scalar("SELECT date('now', 'localtime')").fetch_one(&movies.kit.db).await.unwrap();
        log(&app, "alice", "2026-01-02").await;
        set(&app, "alice", json!(4)).await;
        assert_eq!(set(&app, "alice", json!(9)).await, 204);
        // Eine alte Sichtung nachtragen ist kein neues Schauen.
        log(&app, "alice", "2020-05-05").await;
        assert_eq!(get(&app, "alice").await, 9);

        let entry = log(&app, "alice", &today).await;
        assert_eq!(get(&app, "alice").await, Value::Null);
        call(&app, "alice", "DELETE", &format!("/api/diary/{}", entry["id"]), None).await;
        assert_eq!(get(&app, "alice").await, 9);
        // Alles gelöscht und mit altem Datum neu eingetragen: Es geht ohne los.
        for old in call(&app, "alice", "GET", "/api/diary", None).await.1.as_array().unwrap() {
            call(&app, "alice", "DELETE", &format!("/api/diary/{}", old["id"]), None).await;
        }
        log(&app, "alice", "2026-01-02").await;
        assert_eq!(get(&app, "alice").await, Value::Null);
        set(&app, "alice", json!(6)).await;
        // Wieder vorgemerkt zählt die Priorität der Watchlist.
        list(&app, "alice").await;
        assert_eq!(get(&app, "alice").await, Value::Null);
    }

    #[tokio::test]
    async fn wandert_beim_korrigieren_mit() {
        let (_, app) = app("prio-korrektur").await;
        let at = async |id: i64| call(&app, "alice", "GET", &format!("/api/titles/film/{id}"), None).await.1["priority"].clone();
        let target = json!({ "kind": "film", "tmdb_id": 950 });
        for watchlist in [false, true] {
            if watchlist { list(&app, "alice").await; } else { log(&app, "alice", "2026-01-02").await; }
            set(&app, "alice", json!(7)).await;
            assert_eq!(call(&app, "alice", "PUT", "/api/titles/film/949/mine", Some(target.clone())).await.0, 204);
            assert_eq!((at(949).await, at(950).await), (Value::Null, json!(7)));
            assert_eq!(call(&app, "alice", "POST", "/api/titles/film/949/mine/restore", None).await.0, 204);
            assert_eq!((at(949).await, at(950).await), (json!(7), Value::Null));
        }
    }
}
