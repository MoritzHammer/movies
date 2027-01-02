//! Gruppen mit gemeinsamer Watchlist, nach dem Vorbild des Lesekreises der Bibliothek. Geteilt wird nur, was gerade
//! vorgemerkt ist, und erst nach der eigenen Zusage. Eine zweite Liste gibt es nicht: Die Gruppe zeigt die Listen
//! ihrer Mitglieder zusammen. Gesehenes, Sterne, Notizen und Angefangenes bleiben privat.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection, Transaction};

use crate::{diary::found, rounds, tmdb::Title, Movies};

const MAX_NAME: usize = 60;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/groups", get(list).post(create))
        .route("/groups/{id}", get(show).put(rename).delete(remove))
        .route("/groups/{id}/restore", post(restore))
        .route("/groups/{id}/join", post(join))
        .route("/groups/{id}/leave", post(leave))
        .route("/groups/{id}/return", post(come_back))
        .route("/groups/{id}/members", post(invite))
        .route("/groups/{id}/members/{user_id}", delete(kick))
        .with_state(app)
}

/// Eine Gruppe, wie der Nutzer sie sieht: seine eigene, eine mit Zusage oder eine Einladung.
#[derive(Serialize, sqlx::FromRow)]
pub struct Group {
    pub id: i64,
    pub name: String,
    /// Wer sie angelegt hat.
    owner: String,
    is_owner: bool,
    pub joined: bool,
    /// So viele machen mit, Eingeladene zählen nicht.
    pub members: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct Person {
    id: i64,
    name: String,
}

#[derive(Serialize)]
struct Overview {
    groups: Vec<Group>,
    /// Alle anderen, die Movies schon einmal geöffnet haben.
    people: Vec<Person>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Member {
    id: i64,
    name: String,
    me: bool,
    is_owner: bool,
    joined: bool,
}

#[derive(sqlx::FromRow)]
struct WantedRow {
    #[sqlx(flatten)]
    title: Title,
    wanted_by: String,
    seen: bool,
}

/// Ein Titel und wer ihn vorgemerkt hat, als Nummern der Mitglieder.
#[derive(Serialize)]
struct Wanted {
    #[serde(flatten)]
    title: Title,
    wanted_by: Vec<i64>,
    /// Ob der Nutzer selbst ihn schon gesehen hat. Von anderen verrät die Gruppe das nicht.
    seen: bool,
}

#[derive(Serialize)]
struct Detail {
    #[serde(flatten)]
    group: Group,
    people: Vec<Member>,
    titles: Vec<Wanted>,
    /// Nummer der laufenden Runde „Film finden“.
    round: Option<i64>,
    /// Wen man noch einladen kann, nur für den, der die Gruppe angelegt hat.
    candidates: Vec<Person>,
}

#[derive(Deserialize)]
struct NewGroup {
    name: String,
    #[serde(default)]
    invite: Vec<i64>,
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

#[derive(Deserialize)]
struct Invite {
    user_id: i64,
}

fn checked(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(AppError::bad("Der Name braucht 1 bis 60 Zeichen."));
    }
    Ok(name.into())
}

/// Alle Gruppen, in denen der Nutzer ist oder zu denen er eingeladen ist, Einladungen zuerst.
async fn groups_of(app: &Movies, user: &CurrentUser) -> AppResult<Vec<Group>> {
    let rows = sqlx::query_as(
        "SELECT g.id, g.name, COALESCE(NULLIF(TRIM(o.display_name), ''), o.username) AS owner, g.owner_id = ?1 AS is_owner, m.joined_at IS NOT NULL AS joined,
            (SELECT COUNT(*) FROM group_members a WHERE a.group_id = g.id AND a.joined_at IS NOT NULL AND a.left_at IS NULL) AS members
         FROM groups g JOIN group_members m ON m.group_id = g.id AND m.user_id = ?1 AND m.left_at IS NULL
         JOIN users o ON o.id = g.owner_id
         WHERE g.deleted_at IS NULL ORDER BY m.joined_at IS NOT NULL, g.name COLLATE NOCASE, g.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(rows)
}

/// Offene Einladungen, für „Neu für dich“ und den Hinweis über der Sammlung.
pub async fn invitations(app: &Movies, user: &CurrentUser) -> AppResult<Vec<Group>> {
    Ok(groups_of(app, user).await?.into_iter().filter(|g| !g.joined).collect())
}

/// Fremde Gruppen gibt es nicht, auch nicht als Fehlermeldung.
pub async fn group_of(app: &Movies, user: &CurrentUser, id: i64) -> AppResult<Group> {
    groups_of(app, user).await?.into_iter().find(|g| g.id == id).ok_or(AppError::NotFound)
}

/// Bricht ab, wenn die Gruppe nicht dem Nutzer gehört.
async fn own(db: &mut SqliteConnection, user: &CurrentUser, id: i64) -> AppResult<()> {
    let own: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM groups WHERE id = ? AND owner_id = ? AND deleted_at IS NULL)").bind(id).bind(user.id).fetch_one(db).await?;
    if own { Ok(()) } else { Err(AppError::NotFound) }
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Overview>> {
    let people = sqlx::query_as("SELECT id, COALESCE(NULLIF(TRIM(display_name), ''), username) AS name FROM users WHERE id <> ? ORDER BY name COLLATE NOCASE, id")
        .bind(user.id)
        .fetch_all(&app.kit.db)
        .await?;
    Ok(Json(Overview { groups: groups_of(&app, &user).await?, people }))
}

async fn show(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<Json<Detail>> {
    let group = group_of(&app, &user, id).await?;
    let mut detail = Detail { group, people: vec![], titles: vec![], round: None, candidates: vec![] };
    // Vor der Zusage sieht man nur, wer einlädt.
    if !detail.group.joined {
        return Ok(Json(detail));
    }
    detail.people = sqlx::query_as(
        "SELECT u.id, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS name, u.id = ?2 AS me, u.id = g.owner_id AS is_owner, m.joined_at IS NOT NULL AS joined
         FROM group_members m JOIN users u ON u.id = m.user_id JOIN groups g ON g.id = m.group_id
         WHERE m.group_id = ?1 AND m.left_at IS NULL ORDER BY joined DESC, me DESC, name COLLATE NOCASE, u.id",
    )
    .bind(id)
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    detail.titles = titles(&app, &user, id).await?;
    detail.round = rounds::open_in(&app, id).await?;
    if detail.group.is_owner {
        detail.candidates = sqlx::query_as(
            "SELECT id, COALESCE(NULLIF(TRIM(display_name), ''), username) AS name FROM users u
             WHERE NOT EXISTS (SELECT 1 FROM group_members m WHERE m.group_id = ? AND m.user_id = u.id AND m.left_at IS NULL) ORDER BY name COLLATE NOCASE, id",
        )
        .bind(id)
        .fetch_all(&app.kit.db)
        .await?;
    }
    Ok(Json(detail))
}

/// Was die Mitglieder vorgemerkt haben, das Meistgewünschte zuerst. Selbst eingetragene Titel fehlen, denn nur wer sie
/// angelegt hat, kann sie öffnen. Das Plakat ist das des Nutzers, nicht das, was ein anderer gewählt hat.
async fn titles(app: &Movies, user: &CurrentUser, group_id: i64) -> AppResult<Vec<Wanted>> {
    let rows: Vec<WantedRow> = sqlx::query_as(
        "SELECT t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime, json_group_array(w.user_id) AS wanted_by,
            EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?2 AND v.deleted_at IS NULL) AS seen
         FROM group_members m JOIN watchlist w ON w.user_id = m.user_id AND w.deleted_at IS NULL AND w.started_at IS NULL
         JOIN titles t ON t.id = w.title_id AND t.owner_id IS NULL
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = ?2
         WHERE m.group_id = ?1 AND m.joined_at IS NOT NULL AND m.left_at IS NULL
         GROUP BY t.id ORDER BY COUNT(*) DESC, MAX(w.created_at) DESC, t.id",
    )
    .bind(group_id)
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    rows.into_iter().map(|r| Ok(Wanted { title: r.title, wanted_by: serde_json::from_str(&r.wanted_by)?, seen: r.seen })).collect()
}

async fn create(State(app): State<Movies>, user: CurrentUser, Json(input): Json<NewGroup>) -> AppResult<(StatusCode, Json<serde_json::Value>)> {
    let name = checked(&input.name)?;
    let mut tx = begin_write(&app.kit.db).await?;
    let id: i64 = sqlx::query_scalar("INSERT INTO groups (owner_id, name) VALUES (?, ?) RETURNING id").bind(user.id).bind(name).fetch_one(&mut *tx).await?;
    sqlx::query("INSERT INTO group_members (group_id, user_id, joined_at) VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))").bind(id).bind(user.id).execute(&mut *tx).await?;
    for person in input.invite {
        add_invitation(&mut tx, id, person).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))))
}

/// Wer abgelehnt oder verlassen hat, muss neu zusagen. Wer schon dabei oder eingeladen ist, bleibt es.
async fn add_invitation(tx: &mut Transaction<'static, Sqlite>, group_id: i64, user_id: i64) -> AppResult<()> {
    let known: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = ?)").bind(user_id).fetch_one(&mut **tx).await?;
    if !known {
        return Err(AppError::NotFound);
    }
    sqlx::query(
        "INSERT INTO group_members (group_id, user_id) VALUES (?, ?)
         ON CONFLICT (group_id, user_id) DO UPDATE SET invited_at = excluded.invited_at, joined_at = NULL, left_at = NULL WHERE left_at IS NOT NULL",
    )
    .bind(group_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn invite(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Json(input): Json<Invite>) -> AppResult<StatusCode> {
    let mut tx = begin_write(&app.kit.db).await?;
    own(&mut tx, &user, id).await?;
    add_invitation(&mut tx, id, input.user_id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Nimmt jemanden aus der Gruppe oder zieht die Einladung zurück. Zurück geht es nur mit einer neuen Einladung.
async fn kick(State(app): State<Movies>, user: CurrentUser, Path((id, person)): Path<(i64, i64)>) -> AppResult<StatusCode> {
    let mut tx = begin_write(&app.kit.db).await?;
    own(&mut tx, &user, id).await?;
    if person == user.id {
        return Err(AppError::bad("Deine eigene Gruppe kannst du nur löschen."));
    }
    let done = sqlx::query("DELETE FROM group_members WHERE group_id = ? AND user_id = ?").bind(id).bind(person).execute(&mut *tx).await?;
    tx.commit().await?;
    found(done.rows_affected())
}

async fn rename(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Json(input): Json<Name>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE groups SET name = ? WHERE id = ? AND owner_id = ? AND deleted_at IS NULL").bind(checked(&input.name)?).bind(id).bind(user.id).execute(&app.kit.db).await?;
    found(done.rows_affected())
}

async fn remove(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE groups SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND owner_id = ? AND deleted_at IS NULL").bind(id).bind(user.id).execute(&app.kit.db).await?;
    found(done.rows_affected())
}

async fn restore(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE groups SET deleted_at = NULL WHERE id = ? AND owner_id = ?").bind(id).bind(user.id).execute(&app.kit.db).await?;
    found(done.rows_affected())
}

/// Die Zusage. Erst ab hier sieht die Gruppe die Watchlist des Nutzers und er die der anderen.
async fn join(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    group_of(&app, &user, id).await?;
    let done = sqlx::query("UPDATE group_members SET joined_at = COALESCE(joined_at, strftime('%Y-%m-%dT%H:%M:%SZ', 'now')) WHERE group_id = ? AND user_id = ? AND left_at IS NULL")
        .bind(id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

/// Einladung ablehnen oder Gruppe verlassen. Beides wirkt sofort.
async fn leave(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    if group_of(&app, &user, id).await?.is_owner {
        return Err(AppError::bad("Deine eigene Gruppe kannst du nur löschen."));
    }
    let done = sqlx::query("UPDATE group_members SET left_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE group_id = ? AND user_id = ? AND left_at IS NULL")
        .bind(id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

/// „Rückgängig“ nach dem Verlassen oder Ablehnen: Es gilt wieder, was vorher galt.
async fn come_back(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE group_members SET left_at = NULL WHERE group_id = ? AND user_id = ? AND left_at IS NOT NULL").bind(id).bind(user.id).execute(&app.kit.db).await?;
    found(done.rows_affected())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    /// Legt die Nutzer an und gibt ihre Nummern zurück, wie Alice sie sieht.
    async fn people(app: &Router, names: &[&str]) -> Vec<i64> {
        for name in names {
            call(app, name, "GET", "/api/groups", None).await;
        }
        let (_, all) = call(app, "alice", "GET", "/api/groups", None).await;
        names.iter().map(|n| all["people"].as_array().unwrap().iter().find(|p| p["name"] == *n).unwrap()["id"].as_i64().unwrap()).collect()
    }

    async fn group(app: &Router, invite: &[i64]) -> String {
        let (status, made) = call(app, "alice", "POST", "/api/groups", Some(json!({ "name": " Filmabend ", "invite": invite }))).await;
        assert_eq!(status, 201);
        format!("/api/groups/{}", made["id"])
    }

    async fn want(app: &Router, user: &str, kind: &str, tmdb_id: i64, extra: Value) {
        let mut body = json!({ "kind": kind, "tmdb_id": tmdb_id });
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        assert_eq!(call(app, user, "POST", "/api/watchlist", Some(body)).await.0, 201);
    }

    /// Titel der Gruppe mit der Zahl derer, die sie wollen.
    async fn wanted(app: &Router, user: &str, path: &str) -> Vec<(String, usize)> {
        let (status, detail) = call(app, user, "GET", path, None).await;
        assert_eq!(status, 200);
        detail["titles"].as_array().unwrap().iter().map(|t| (t["title"].as_str().unwrap().into(), t["wanted_by"].as_array().unwrap().len())).collect()
    }

    /// Pflichttest: Wer nicht eingeladen ist, sieht und ändert nichts. Wer eingeladen ist, sieht vor der Zusage nur die Einladung.
    #[tokio::test]
    async fn fremde_sehen_nichts_und_eingeladene_erst_nach_der_zusage() {
        let (_, app) = app("groups").await;
        let ids = people(&app, &["bob", "carl"]).await;
        want(&app, "alice", "film", 949, json!({})).await;
        want(&app, "bob", "serie", 1396, json!({})).await;
        let path = group(&app, &ids[..1]).await;

        assert_eq!(call(&app, "carl", "GET", "/api/groups", None).await.1["groups"], json!([]));
        for (method, url, body) in [
            ("GET", path.clone(), None), ("PUT", path.clone(), Some(json!({ "name": "Meins" }))), ("DELETE", path.clone(), None), ("POST", format!("{path}/restore"), None),
            ("POST", format!("{path}/join"), None), ("POST", format!("{path}/leave"), None), ("POST", format!("{path}/return"), None),
            ("POST", format!("{path}/members"), Some(json!({ "user_id": ids[1] }))), ("DELETE", format!("{path}/members/{}", ids[0]), None),
        ] {
            assert_eq!(call(&app, "carl", method, &url, body.clone()).await.0, 404, "Carl: {method} {url}");
            // Bob ist nur eingeladen. Umbenennen, löschen, einladen und entfernen darf er nie.
            if !url.ends_with("/join") && !url.ends_with("/leave") && method != "GET" {
                assert_eq!(call(&app, "bob", method, &url, body).await.0, 404, "Bob: {method} {url}");
            }
        }

        let (_, invited) = call(&app, "bob", "GET", &path, None).await;
        assert_eq!((&invited["name"], &invited["owner"], &invited["joined"]), (&json!("Filmabend"), &json!("alice"), &json!(false)));
        assert_eq!((&invited["people"], &invited["titles"], &invited["candidates"]), (&json!([]), &json!([]), &json!([])));
        // Auch Alice sieht noch nichts von Bob.
        assert_eq!(wanted(&app, "alice", &path).await, [("Heat".into(), 1)]);

        assert_eq!(call(&app, "bob", "POST", &format!("{path}/join"), None).await.0, 204);
        assert_eq!(wanted(&app, "alice", &path).await.len(), 2);
        want(&app, "bob", "film", 949, json!({})).await;
        assert_eq!(wanted(&app, "bob", &path).await, [("Heat".into(), 2), ("Breaking Bad".into(), 1)]);
        assert_eq!(call(&app, "bob", "GET", &path, None).await.1["candidates"], json!([]));
    }

    #[tokio::test]
    async fn nur_vorgemerktes_wird_geteilt() {
        let (_, app) = app("groups-privat").await;
        let ids = people(&app, &["bob"]).await;
        let path = group(&app, &ids).await;
        call(&app, "bob", "POST", &format!("{path}/join"), None).await;

        // Angefangenes, Gesehenes und selbst Eingetragenes bleibt bei Bob.
        want(&app, "bob", "serie", 1396, json!({ "started": true })).await;
        let (_, own) = call(&app, "bob", "POST", "/api/titles/film", Some(json!({ "title": "Omas Video" }))).await;
        want(&app, "bob", "film", own["tmdb_id"].as_i64().unwrap(), json!({})).await;
        assert!(wanted(&app, "alice", &path).await.is_empty());

        want(&app, "alice", "film", 949, json!({})).await;
        call(&app, "bob", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02", "rating": 9, "note": "geheim" }))).await;
        let (_, seen) = call(&app, "alice", "GET", &path, None).await;
        assert_eq!((&seen["titles"][0]["wanted_by"].as_array().unwrap().len(), &seen["titles"][0]["seen"]), (&1, &json!(false)));
        assert!(!seen.to_string().contains("geheim") && seen["titles"][0].get("rating").is_none());
        // Bob selbst sieht, dass er den Film schon kennt.
        assert_eq!(call(&app, "bob", "GET", &path, None).await.1["titles"][0]["seen"], true);
    }

    #[tokio::test]
    async fn verlassen_wirkt_sofort_und_geht_rueckgaengig() {
        let (_, app) = app("groups-verlassen").await;
        let ids = people(&app, &["bob"]).await;
        let path = group(&app, &ids).await;
        want(&app, "bob", "film", 949, json!({})).await;
        let post = async |user: &str, what: &str| call(&app, user, "POST", &format!("{path}/{what}"), None).await.0;

        // Abgelehnt und zurückgeholt ist es wieder nur eine Einladung.
        assert_eq!(post("bob", "leave").await, 204);
        assert_eq!(call(&app, "bob", "GET", &path, None).await.0, 404);
        assert_eq!(post("bob", "join").await, 404);
        assert_eq!(post("bob", "return").await, 204);
        assert_eq!(call(&app, "bob", "GET", &path, None).await.1["joined"], false);

        assert_eq!(post("bob", "join").await, 204);
        assert_eq!(wanted(&app, "alice", &path).await.len(), 1);
        assert_eq!(post("bob", "leave").await, 204);
        assert!(wanted(&app, "alice", &path).await.is_empty());
        assert_eq!(post("bob", "return").await, 204);
        assert_eq!(wanted(&app, "alice", &path).await.len(), 1);

        // Neu eingeladen muss er neu zusagen. Wer dabei ist, bleibt es trotz zweiter Einladung.
        let invite = async || call(&app, "alice", "POST", &format!("{path}/members"), Some(json!({ "user_id": ids[0] }))).await.0;
        assert_eq!(invite().await, 204);
        assert_eq!(wanted(&app, "alice", &path).await.len(), 1);
        post("bob", "leave").await;
        assert_eq!(invite().await, 204);
        assert!(wanted(&app, "alice", &path).await.is_empty());

        // Entfernt kommt er nicht allein zurück.
        post("bob", "join").await;
        assert_eq!(call(&app, "alice", "DELETE", &format!("{path}/members/{}", ids[0]), None).await.0, 204);
        assert_eq!(post("bob", "return").await, 404);
        assert!(wanted(&app, "alice", &path).await.is_empty());
    }

    #[tokio::test]
    async fn anlegen_umbenennen_loeschen_und_einladung_als_neuigkeit() {
        let (_, app) = app("groups-verwalten").await;
        let ids = people(&app, &["bob"]).await;
        for (body, status) in [(json!({ "name": "  " }), 400), (json!({ "name": "x".repeat(61) }), 400), (json!({ "name": "A", "invite": [999] }), 404)] {
            assert_eq!(call(&app, "alice", "POST", "/api/groups", Some(body)).await.0, status);
        }
        assert_eq!(call(&app, "alice", "GET", "/api/groups", None).await.1["groups"], json!([]));

        let path = group(&app, &ids).await;
        assert_eq!(call(&app, "bob", "GET", "/api/news", None).await.1["invitations"][0]["name"], "Filmabend");
        assert_eq!(call(&app, "alice", "GET", "/api/news", None).await.1["invitations"], json!([]));
        assert_eq!(call(&app, "alice", "PUT", &path, Some(json!({ "name": "Kino" }))).await.0, 204);
        assert_eq!(call(&app, "bob", "GET", &path, None).await.1["name"], "Kino");
        assert_eq!(call(&app, "alice", "POST", &format!("{path}/leave"), None).await.0, 400);
        let me = call(&app, "alice", "GET", &path, None).await.1["people"][0]["id"].clone();
        assert_eq!(call(&app, "alice", "DELETE", &format!("{path}/members/{me}"), None).await.0, 400);

        assert_eq!(call(&app, "alice", "DELETE", &path, None).await.0, 204);
        assert_eq!(call(&app, "bob", "POST", &format!("{path}/join"), None).await.0, 404);
        assert_eq!(call(&app, "bob", "GET", "/api/news", None).await.1["invitations"], json!([]));
        assert_eq!(call(&app, "alice", "POST", &format!("{path}/restore"), None).await.0, 204);
        assert_eq!(call(&app, "bob", "GET", "/api/groups", None).await.1["groups"][0]["name"], "Kino");
    }
}
