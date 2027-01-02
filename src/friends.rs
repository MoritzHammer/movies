//! Freunde sehen gegenseitig, was sie gesehen haben, mit Tag und Sternen, nach dem Vorbild des Lesekreises der
//! Bibliothek. Erst wenn beide zugestimmt haben, und nur über die Sicht `friends`. Notizen, Watchlist, Angefangenes und
//! selbst eingetragene Titel bleiben privat.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};

use crate::{diary::found, tmdb::Title, Movies};

/// So viele Einträge kommen auf einmal unter „Zuletzt gesehen“.
const PAGE: i64 = 10;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/friends", get(list).post(ask))
        .route("/friends/feed", get(feed))
        .route("/friends/{id}", get(show).delete(end))
        .route("/friends/{id}/accept", post(accept))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Person {
    id: i64,
    name: String,
}

#[derive(Serialize, sqlx::FromRow)]
struct Friend {
    id: i64,
    name: String,
    /// So viele verschiedene Titel hat er gesehen, ohne selbst eingetragene.
    titles: i64,
}

#[derive(Serialize)]
struct Overview {
    friends: Vec<Friend>,
    /// Wer den Nutzer gefragt hat und noch wartet.
    incoming: Vec<Person>,
    /// Wen der Nutzer gefragt hat.
    outgoing: Vec<Person>,
    /// Alle anderen, die Movies schon einmal geöffnet haben.
    people: Vec<Person>,
}

/// Eine Sichtung eines Freundes und was der Nutzer selbst mit dem Titel gemacht hat.
#[derive(Serialize, sqlx::FromRow)]
struct Watched {
    #[serde(flatten)]
    #[sqlx(flatten)]
    title: Title,
    friend_id: i64,
    friend: String,
    season: Option<i64>,
    watched_on: String,
    rating: Option<i64>,
    /// Die neuesten eigenen Sterne für denselben Film, dieselbe Serie oder Staffel.
    my_rating: Option<i64>,
    i_saw: bool,
    i_want: bool,
}

#[derive(Serialize)]
struct Feed {
    entries: Vec<Watched>,
    more: bool,
}

#[derive(Serialize)]
struct Detail {
    id: i64,
    name: String,
    entries: Vec<Watched>,
}

#[derive(Deserialize)]
struct Ask {
    user_id: i64,
}

#[derive(Deserialize)]
struct Offset {
    #[serde(default)]
    offset: i64,
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Overview>> {
    let friends = sqlx::query_as(
        "SELECT u.id, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS name,
            (SELECT COUNT(DISTINCT v.title_id) FROM viewings v JOIN titles t ON t.id = v.title_id AND t.owner_id IS NULL WHERE v.user_id = u.id AND v.deleted_at IS NULL) AS titles
         FROM friends f JOIN users u ON u.id = f.friend_id WHERE f.user_id = ? ORDER BY name COLLATE NOCASE, u.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let outgoing = sqlx::query_as(
        "SELECT u.id, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS name FROM friendships f JOIN users u ON u.id = f.addressee_id
         WHERE f.requester_id = ? AND f.accepted_at IS NULL ORDER BY name COLLATE NOCASE, u.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let people = sqlx::query_as(
        "SELECT id, COALESCE(NULLIF(TRIM(display_name), ''), username) AS name FROM users u
         WHERE id <> ?1 AND NOT EXISTS (SELECT 1 FROM friendships f WHERE (f.requester_id = ?1 AND f.addressee_id = u.id) OR (f.addressee_id = ?1 AND f.requester_id = u.id))
         ORDER BY name COLLATE NOCASE, id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(Overview { friends, incoming: requests(&app, &user).await?, outgoing, people }))
}

/// Offene Anfragen an den Nutzer, auch für „Neu für dich“ und den Hinweis über der Sammlung.
pub async fn requests(app: &Movies, user: &CurrentUser) -> AppResult<Vec<Person>> {
    let rows = sqlx::query_as(
        "SELECT u.id, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS name FROM friendships f JOIN users u ON u.id = f.requester_id
         WHERE f.addressee_id = ? AND f.accepted_at IS NULL ORDER BY f.requested_at, u.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(rows)
}

/// Fragt jemanden. Hat er selbst schon gefragt, wollen es beide, und es gilt sofort.
async fn ask(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Ask>) -> AppResult<StatusCode> {
    if input.user_id == user.id {
        return Err(AppError::bad("Dich selbst kannst du nicht hinzufügen."));
    }
    let mut tx = begin_write(&app.kit.db).await?;
    let known: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = ?)").bind(input.user_id).fetch_one(&mut *tx).await?;
    if !known {
        return Err(AppError::NotFound);
    }
    let answered = sqlx::query("UPDATE friendships SET accepted_at = COALESCE(accepted_at, strftime('%Y-%m-%dT%H:%M:%SZ', 'now')) WHERE requester_id = ? AND addressee_id = ?")
        .bind(input.user_id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    if answered.rows_affected() == 0 {
        sqlx::query("INSERT INTO friendships (requester_id, addressee_id) VALUES (?, ?) ON CONFLICT DO NOTHING").bind(user.id).bind(input.user_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Die Zusage. Nur wer gefragt wurde, kann sie geben.
async fn accept(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE friendships SET accepted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE requester_id = ? AND addressee_id = ? AND accepted_at IS NULL")
        .bind(id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

/// Ablehnen, die eigene Anfrage zurückziehen oder nicht mehr teilen. Wirkt sofort und für beide.
async fn end(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("DELETE FROM friendships WHERE (requester_id = ?1 AND addressee_id = ?2) OR (requester_id = ?2 AND addressee_id = ?1)")
        .bind(user.id)
        .bind(id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

async fn feed(State(app): State<Movies>, user: CurrentUser, Query(Offset { offset }): Query<Offset>) -> AppResult<Json<Feed>> {
    let mut entries = watched(&app, &user, None, PAGE + 1, offset.max(0)).await?;
    let more = entries.len() > PAGE as usize;
    entries.truncate(PAGE as usize);
    Ok(Json(Feed { entries, more }))
}

/// Wer kein Freund ist, den gibt es hier nicht, auch nicht als Fehlermeldung.
async fn show(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<Json<Detail>> {
    let name = sqlx::query_scalar("SELECT COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) FROM friends f JOIN users u ON u.id = f.friend_id WHERE f.user_id = ? AND f.friend_id = ?")
        .bind(user.id)
        .bind(id)
        .fetch_optional(&app.kit.db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(Detail { id, name, entries: watched(&app, &user, Some(id), -1, 0).await? }))
}

/// Was Freunde gesehen haben, neueste zuerst. Das Plakat ist das des Nutzers, nicht das, was der Freund gewählt hat.
async fn watched(app: &Movies, user: &CurrentUser, only: Option<i64>, limit: i64, offset: i64) -> AppResult<Vec<Watched>> {
    let rows = sqlx::query_as(
        "SELECT t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime, u.id AS friend_id, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS friend,
            v.season, v.watched AS watched_on, v.rating,
            (SELECT m.rating FROM viewings m WHERE m.user_id = ?1 AND m.title_id = t.id AND m.season IS v.season AND m.deleted_at IS NULL AND m.rating IS NOT NULL
             ORDER BY m.watched_on DESC, m.id DESC LIMIT 1) AS my_rating,
            EXISTS (SELECT 1 FROM viewings m WHERE m.user_id = ?1 AND m.title_id = t.id AND m.deleted_at IS NULL) AS i_saw,
            EXISTS (SELECT 1 FROM watchlist w WHERE w.user_id = ?1 AND w.title_id = t.id AND w.deleted_at IS NULL) AS i_want
         FROM friends f JOIN users u ON u.id = f.friend_id
         JOIN viewings v ON v.user_id = f.friend_id AND v.deleted_at IS NULL
         JOIN titles t ON t.id = v.title_id AND t.owner_id IS NULL
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = ?1
         WHERE f.user_id = ?1 AND (?2 IS NULL OR f.friend_id = ?2)
         ORDER BY v.watched_on DESC, v.id DESC LIMIT ?3 OFFSET ?4",
    )
    .bind(user.id)
    .bind(only)
    .bind(limit)
    .bind(offset)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    /// Legt die Nutzer an und gibt ihre Nummern zurück.
    async fn people<const N: usize>(app: &Router, names: [&str; N]) -> [i64; N] {
        let mut ids = [0; N];
        for name in names {
            call(app, name, "GET", "/api/friends", None).await;
        }
        for (id, name) in ids.iter_mut().zip(names) {
            let other = names.iter().find(|n| **n != name).unwrap();
            let (_, all) = call(app, other, "GET", "/api/friends", None).await;
            *id = all["people"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["id"].as_i64().unwrap();
        }
        ids
    }

    async fn log(app: &Router, user: &str, kind: &str, tmdb_id: i64, extra: Value) {
        let mut body = json!({ "kind": kind, "tmdb_id": tmdb_id, "watched_on": "2026-01-02" });
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        assert_eq!(call(app, user, "POST", "/api/diary", Some(body)).await.0, 201);
    }

    async fn ask(app: &Router, user: &str, id: i64) -> u16 {
        call(app, user, "POST", "/api/friends", Some(json!({ "user_id": id }))).await.0.into()
    }

    async fn feed(app: &Router, user: &str) -> Value {
        call(app, user, "GET", "/api/friends/feed", None).await.1["entries"].clone()
    }

    /// Pflichttest: Ohne Zusage sieht niemand etwas, und nur der Gefragte kann zusagen.
    #[tokio::test]
    async fn fremde_sehen_nichts_und_erst_die_zusage_teilt() {
        let (_, app) = app("friends").await;
        let [alice, bob, carl] = people(&app, ["alice", "bob", "carl"]).await;
        log(&app, "alice", "film", 949, json!({ "rating": 9 })).await;
        log(&app, "bob", "serie", 1396, json!({ "season": 1, "rating": 8 })).await;
        assert_eq!(ask(&app, "alice", bob).await, 204);

        // Gefragt ist noch nicht geteilt, in keine Richtung. Alice kann sich nicht selbst zusagen, auch nicht durch nochmaliges Fragen.
        assert_eq!(ask(&app, "alice", bob).await, 204);
        assert_eq!(call(&app, "alice", "POST", &format!("/api/friends/{bob}/accept"), None).await.0, 404);
        for (user, other) in [("alice", bob), ("bob", alice), ("carl", alice), ("carl", bob)] {
            assert_eq!(feed(&app, user).await, json!([]), "{user}");
            assert_eq!(call(&app, user, "GET", &format!("/api/friends/{other}"), None).await.0, 404, "{user}");
        }
        assert_eq!(call(&app, "bob", "GET", "/api/news", None).await.1["friends"], json!([{ "id": alice, "name": "alice" }]));

        // Carl kann an der Anfrage der beiden nichts ändern.
        for id in [alice, bob] {
            assert_eq!(call(&app, "carl", "POST", &format!("/api/friends/{id}/accept"), None).await.0, 404);
            assert_eq!(call(&app, "carl", "DELETE", &format!("/api/friends/{id}"), None).await.0, 404);
        }

        assert_eq!(call(&app, "bob", "POST", &format!("/api/friends/{alice}/accept"), None).await.0, 204);
        let seen = feed(&app, "bob").await;
        assert_eq!((&seen[0]["title"], &seen[0]["friend"], &seen[0]["rating"], &seen[0]["i_saw"]), (&json!("Heat"), &json!("alice"), &json!(9), &json!(false)));
        let (_, page) = call(&app, "alice", "GET", &format!("/api/friends/{bob}"), None).await;
        assert_eq!((&page["name"], &page["entries"][0]["season"]), (&json!("bob"), &json!(1)));
        let (_, all) = call(&app, "alice", "GET", "/api/friends", None).await;
        assert_eq!(all, json!({ "friends": [{ "id": bob, "name": "bob", "titles": 1 }], "incoming": [], "outgoing": [], "people": [{ "id": carl, "name": "carl" }] }));

        // Carl ist mit Bob befreundet und sieht trotzdem nichts von Alice.
        ask(&app, "carl", bob).await;
        ask(&app, "bob", carl).await;
        assert_eq!(feed(&app, "carl").await.as_array().unwrap().len(), 1);
        assert_eq!(call(&app, "carl", "GET", &format!("/api/friends/{alice}"), None).await.0, 404);
    }

    #[tokio::test]
    async fn notizen_eigene_titel_und_watchlist_bleiben_privat() {
        let (_, app) = app("friends-privat").await;
        let [alice, bob] = people(&app, ["alice", "bob"]).await;
        ask(&app, "alice", bob).await;
        ask(&app, "bob", alice).await;
        log(&app, "bob", "film", 949, json!({ "rating": 7, "note": "geheim" })).await;
        let (_, own) = call(&app, "bob", "POST", "/api/titles/film", Some(json!({ "title": "Omas Video" }))).await;
        log(&app, "bob", "film", own["tmdb_id"].as_i64().unwrap(), json!({})).await;
        call(&app, "bob", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await;

        for path in ["/api/friends/feed".to_string(), format!("/api/friends/{bob}")] {
            let (_, body) = call(&app, "alice", "GET", &path, None).await;
            assert_eq!(body["entries"].as_array().unwrap().len(), 1, "{path}");
            assert!(!body.to_string().contains("geheim") && body["entries"][0].get("note").is_none(), "{path}");
        }
        assert_eq!(call(&app, "alice", "GET", "/api/friends", None).await.1["friends"][0]["titles"], 1);

        // Gelöschtes verschwindet auch beim Freund.
        let (_, diary) = call(&app, "bob", "GET", "/api/diary", None).await;
        for e in diary.as_array().unwrap() {
            call(&app, "bob", "DELETE", &format!("/api/diary/{}", e["id"]), None).await;
        }
        assert_eq!(feed(&app, "alice").await, json!([]));
    }

    #[tokio::test]
    async fn eigene_sterne_stehen_daneben_und_es_kommt_seitenweise() {
        let (_, app) = app("friends-vergleich").await;
        let [alice, bob] = people(&app, ["alice", "bob"]).await;
        ask(&app, "alice", bob).await;
        ask(&app, "bob", alice).await;
        for day in 1..=11 {
            log(&app, "bob", "serie", 1396, json!({ "season": 1, "watched_on": format!("2026-02-{day:02}") })).await;
        }
        log(&app, "alice", "serie", 1396, json!({ "season": 1, "rating": 4, "watched_on": "2025-01-01" })).await;
        log(&app, "alice", "serie", 1396, json!({ "season": 1, "rating": 10, "watched_on": "2025-02-01" })).await;
        log(&app, "alice", "serie", 1396, json!({ "season": 2, "rating": 2, "watched_on": "2025-03-01" })).await;

        let (_, first) = call(&app, "alice", "GET", "/api/friends/feed", None).await;
        assert_eq!((first["entries"].as_array().unwrap().len(), &first["more"]), (10, &json!(true)));
        assert_eq!((&first["entries"][0]["watched_on"], &first["entries"][0]["my_rating"], &first["entries"][0]["i_saw"]), (&json!("2026-02-11"), &json!(10), &json!(true)));
        let (_, rest) = call(&app, "alice", "GET", "/api/friends/feed?offset=10", None).await;
        assert_eq!((&rest["entries"][0]["watched_on"], &rest["more"]), (&json!("2026-02-01"), &json!(false)));
    }

    #[tokio::test]
    async fn ablehnen_zurueckziehen_und_beenden_wirken_sofort() {
        let (_, app) = app("friends-ende").await;
        let [alice, bob] = people(&app, ["alice", "bob"]).await;
        assert_eq!((ask(&app, "alice", alice).await, ask(&app, "alice", 999).await), (400, 404));
        log(&app, "bob", "film", 949, json!({})).await;
        let end = async |user: &str, id: i64| call(&app, user, "DELETE", &format!("/api/friends/{id}"), None).await.0;

        ask(&app, "alice", bob).await;
        assert_eq!(end("alice", bob).await, 204);
        assert_eq!(call(&app, "bob", "POST", &format!("/api/friends/{alice}/accept"), None).await.0, 404);
        ask(&app, "alice", bob).await;
        assert_eq!(end("bob", alice).await, 204);
        assert_eq!(end("bob", alice).await, 404);

        // Beide gefragt heißt beide einverstanden. Danach beendet es der, der zuerst gefragt hat.
        ask(&app, "alice", bob).await;
        ask(&app, "bob", alice).await;
        assert_eq!(feed(&app, "alice").await.as_array().unwrap().len(), 1);
        assert_eq!(end("alice", bob).await, 204);
        assert_eq!(feed(&app, "alice").await, json!([]));
        assert_eq!(call(&app, "bob", "GET", &format!("/api/friends/{alice}"), None).await.0, 404);
        assert_eq!(ask(&app, "alice", bob).await, 204);
        assert_eq!(feed(&app, "alice").await, json!([]));
    }
}
