use std::sync::{Arc, Mutex};

use axum::{extract::{Path, State}, http::StatusCode, routing::get, Router};
use bauhaus_kit::testing::{call, config};
use serde_json::{json, Value};

use super::{people, sync_all, Letterboxd};
use crate::{
    testing::{fake_tmdb, serve, UNREACHABLE},
    tmdb::Tmdb,
    Movies,
};

/// Nachgebautes Letterboxd. Es gibt „alice_lb“ und mit demselben Inhalt „anna“, leer heißt ausgefallen.
#[derive(Clone, Default)]
struct Feed(Arc<Mutex<String>>);

impl Feed {
    /// Einträge als Nummer, Tag und Sterne, alle zu „Heat“.
    fn set(&self, items: &[(i64, &str, &str)]) {
        self.set_film(949, items);
    }

    fn set_film(&self, tmdb_id: i64, items: &[(i64, &str, &str)]) {
        let items: String = items
            .iter()
            .map(|(entry, day, stars)| {
                let rating = if stars.is_empty() { String::new() } else { format!("<l:memberRating>{stars}</l:memberRating>") };
                format!("<item><guid>letterboxd-watch-{entry}</guid><l:watchedDate>{day}</l:watchedDate>{rating}<t:movieId>{tmdb_id}</t:movieId></item>")
            })
            .collect();
        *self.0.lock().unwrap() = format!("<rss xmlns:l='https://letterboxd.com' xmlns:t='https://themoviedb.org'><channel>{items}</channel></rss>");
    }

    fn fail(&self) {
        self.0.lock().unwrap().clear();
    }
}

async fn app_with(name: &'static str, tmdb: String) -> (Feed, Movies, Router) {
    let feed = Feed::default();
    feed.set(&[]);
    let answer = |State(feed): State<Feed>, Path(name): Path<String>| async move {
        let body = feed.0.lock().unwrap().clone();
        match name.as_str() {
            "alice_lb" | "anna" if body.is_empty() => (StatusCode::FORBIDDEN, body),
            "alice_lb" | "anna" => (StatusCode::OK, body),
            _ => (StatusCode::NOT_FOUND, "<html></html>".into()),
        }
    };
    let base = serve(Router::new().route("/{name}/rss/", get(answer)).with_state(feed.clone())).await;
    let tmdb = Tmdb::new(tmdb.clone(), tmdb, Some("kurz".into())).unwrap();
    let (movies, app) = crate::build(config(name), crate::Services { tmdb, jellyseerr: None, jellyfin: None, letterboxd: Letterboxd::new(base).unwrap(), omdb: None, ntfy: None, iptv: None }).await.unwrap();
    (feed, movies, app)
}

async fn app(name: &'static str) -> (Feed, Movies, Router) {
    app_with(name, fake_tmdb().await).await
}

async fn connect(app: &Router, user: &str) -> (u16, Value) {
    call(app, user, "PUT", "/api/letterboxd", Some(json!({ "username": "Alice_LB" }))).await
}

/// Tag und Bewertung, neueste zuerst.
async fn diary(app: &Router, user: &str) -> Vec<(String, Option<i64>)> {
    let (_, list) = call(app, user, "GET", "/api/diary", None).await;
    list.as_array().unwrap().iter().map(|e| (e["watched_on"].as_str().unwrap().into(), e["rating"].as_i64())).collect()
}

async fn log(app: &Router, day: &str, rating: i64) -> String {
    let (status, entry) = call(app, "alice", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": day, "rating": rating }))).await;
    assert_eq!(status, 201);
    format!("/api/diary/{}", entry["id"])
}

fn day(day: &str, rating: i64) -> (String, Option<i64>) {
    (day.into(), Some(rating))
}

/// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
#[tokio::test]
async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
    let (feed, movies, app) = app("feed-isolation").await;
    feed.set(&[(1, "2026-01-02", "4.5")]);
    assert_eq!(connect(&app, "alice").await, (200, json!({ "found": 1, "new": 1 })));
    assert_eq!(call(&app, "bob", "GET", "/api/letterboxd", None).await.1, json!({ "username": null, "checked_at": null, "problem": null }));
    assert_eq!(call(&app, "bob", "DELETE", "/api/letterboxd", None).await.0, 204);
    let (_, status) = call(&app, "alice", "GET", "/api/letterboxd", None).await;
    assert_eq!((&status["username"], status["checked_at"].is_string()), (&json!("alice_lb"), true));
    assert!(diary(&app, "bob").await.is_empty());

    // Derselbe Name bei Bob: eigene Einträge, und Alices Eintrag bleibt ihrer.
    assert_eq!(connect(&app, "bob").await.1["new"], 1);
    feed.set(&[(1, "2026-01-02", "1.0")]);
    call(&app, "bob", "DELETE", "/api/letterboxd", None).await;
    sync_all(&movies).await.unwrap();
    assert_eq!(diary(&app, "alice").await, [day("2026-01-02", 2)]);
    assert_eq!(diary(&app, "bob").await, [day("2026-01-02", 9)]);
}

#[tokio::test]
async fn eigenes_kommt_ueber_letterboxd_nicht_doppelt_zurueck() {
    let (feed, movies, app) = app("feed-rueckweg").await;
    let own = log(&app, "2026-01-02", 8).await;
    // In Letterboxd eingetragen, dort mit anderen Sternen: Was von Hand kam, gilt.
    feed.set(&[(1, "2026-01-02", "3.0")]);
    assert_eq!(connect(&app, "alice").await.1["new"], 0);
    assert_eq!(diary(&app, "alice").await, [day("2026-01-02", 8)]);
    // Auch nach einer Änderung des Tages bleibt es derselbe Eintrag.
    call(&app, "alice", "PUT", &own, Some(json!({ "watched_on": "2026-01-01", "rating": 7 }))).await;
    sync_all(&movies).await.unwrap();
    assert_eq!(diary(&app, "alice").await, [day("2026-01-01", 7)]);
    // Die Datei für Letterboxd enthält nicht, was dort schon steht.
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM viewings").fetch_one(&movies.kit.db).await.unwrap();
    assert_eq!(count, 1);
    assert!(!export(&app).await.contains("Heat"));
}

async fn export(app: &Router) -> String {
    use tower::ServiceExt as _;
    let mut req = axum::http::Request::get("/api/export/letterboxd.csv").header("remote-user", "alice").body(axum::body::Body::empty()).unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo("127.0.0.1:4000".parse::<std::net::SocketAddr>().unwrap()));
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), 200);
    String::from_utf8(axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
}

#[tokio::test]
async fn aenderungen_dort_kommen_an_loeschen_hier_bleibt() {
    let (feed, movies, app) = app("feed-folgen").await;
    call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 949 }))).await;
    feed.set(&[(1, "2026-01-02", "")]);
    connect(&app, "alice").await;
    assert_eq!(diary(&app, "alice").await, [("2026-01-02".into(), None)]);
    assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1, json!([]));

    feed.set(&[(1, "2026-01-03", "4.0")]);
    sync_all(&movies).await.unwrap();
    assert_eq!(diary(&app, "alice").await, [day("2026-01-03", 8)]);

    // Zweimal am selben Tag sind bei Letterboxd zwei Einträge, also auch hier.
    feed.set(&[(1, "2026-01-03", "4.0"), (2, "2026-01-03", "5.0")]);
    sync_all(&movies).await.unwrap();
    assert_eq!(diary(&app, "alice").await, [day("2026-01-03", 10), day("2026-01-03", 8)]);

    // Dort gelöscht und neu angelegt: kein weiterer Eintrag.
    feed.set(&[(2, "2026-01-03", "5.0"), (3, "2026-01-03", "4.5")]);
    sync_all(&movies).await.unwrap();
    assert_eq!(diary(&app, "alice").await, [day("2026-01-03", 10), day("2026-01-03", 9)]);

    let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
    for entry in list.as_array().unwrap() {
        assert_eq!(call(&app, "alice", "DELETE", &format!("/api/diary/{}", entry["id"]), None).await.0, 204);
    }
    sync_all(&movies).await.unwrap();
    call(&app, "alice", "DELETE", "/api/letterboxd", None).await;
    connect(&app, "alice").await;
    assert!(diary(&app, "alice").await.is_empty());
}

#[tokio::test]
async fn bewertung_von_imdb_an_anderem_tag_bleibt() {
    let (feed, movies, app) = app("feed-imdb").await;
    log(&app, "2020-05-01", 8).await;
    sqlx::query("UPDATE viewings SET source = 'imdb'").execute(&movies.kit.db).await.unwrap();
    feed.set(&[(1, "2026-01-02", "4.5")]);
    connect(&app, "alice").await;
    assert_eq!(diary(&app, "alice").await, [day("2026-01-02", 9), day("2020-05-01", 8)]);
}

#[tokio::test]
async fn fehler_werden_erklaert_und_aendern_nichts() {
    let (feed, movies, app) = app("feed-fehler").await;
    for (name, expected) in [("../admin", "kein Name"), ("niemand", "gibt es bei Letterboxd nicht")] {
        let (status, body) = call(&app, "alice", "PUT", "/api/letterboxd", Some(json!({ "username": name }))).await;
        assert_eq!(status, 400);
        assert!(body["message"].as_str().unwrap().contains(expected), "{body}");
    }
    feed.set(&[(1, "2026-01-02", "4.5")]);
    connect(&app, "alice").await;
    feed.fail();
    sync_all(&movies).await.unwrap();
    let (_, status) = call(&app, "alice", "GET", "/api/letterboxd", None).await;
    assert!(status["problem"].as_str().unwrap().contains("öffentlich"));
    assert!(status["checked_at"].is_string());
    assert_eq!(diary(&app, "alice").await.len(), 1);

    // Unbekannte Titel halten den Rest nicht auf.
    feed.set_film(5, &[(9, "2026-01-02", "")]);
    assert_eq!(connect(&app, "alice").await, (200, json!({ "found": 1, "new": 0 })));
    assert_eq!(call(&app, "alice", "GET", "/api/letterboxd", None).await.1["problem"], Value::Null);
}

#[tokio::test]
async fn ausfall_von_tmdb_wird_nachgeholt() {
    let (feed, _, app) = app_with("feed-tmdb", UNREACHABLE.into()).await;
    feed.set(&[(1, "2026-01-02", "4.5")]);
    assert_eq!(connect(&app, "alice").await.0, 502);
    let (_, status) = call(&app, "alice", "GET", "/api/letterboxd", None).await;
    assert_eq!(status["username"], "alice_lb");
    assert!(status["problem"].as_str().unwrap().contains("TMDB"));
    assert!(diary(&app, "alice").await.is_empty());
}

#[tokio::test]
async fn aufgeraeumtes_bleibt_vorgemerkt_bis_zur_naechsten_sichtung() {
    let (feed, movies, app) = app("feed-aufraeumen").await;
    feed.set(&[(1, "2026-01-02", "")]);
    connect(&app, "alice").await;
    assert_eq!(call(&app, "alice", "POST", "/api/titles/film/949/mine/tidy", Some(json!({ "watchlist": true }))).await.0, 200);
    // Eine alte Sichtung, die der Feed erst jetzt zeigt, kommt nicht dazu.
    feed.set(&[(1, "2026-01-02", ""), (2, "2025-01-02", "")]);
    sync_all(&movies).await.unwrap();
    assert!(diary(&app, "alice").await.is_empty());
    assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1[0]["title"], "Heat");
    // Heute wirklich gesehen: Das zählt.
    let today: String = sqlx::query_scalar("SELECT date('now', 'localtime')").fetch_one(&movies.kit.db).await.unwrap();
    feed.set(&[(1, "2026-01-02", ""), (3, &today, "4.0")]);
    sync_all(&movies).await.unwrap();
    assert_eq!(diary(&app, "alice").await, [day(&today, 8)]);
    assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1, json!([]));
}

#[tokio::test]
async fn entferntes_und_berichtigtes_kommt_nicht_zurueck() {
    let (feed, movies, app) = app("feed-korrektur").await;
    feed.set(&[(1, "2026-01-02", "4.0")]);
    for user in ["alice", "bob"] {
        connect(&app, user).await;
    }
    let mine = "/api/titles/film/949/mine";
    assert_eq!(call(&app, "alice", "DELETE", mine, None).await.0, 204);
    assert_eq!(call(&app, "bob", "PUT", mine, Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await.0, 204);
    // Derselbe Eintrag mit anderen Sternen, dazu ein zweiter, den der Feed erst jetzt zeigt.
    feed.set(&[(1, "2026-01-02", "1.0"), (2, "2026-01-05", "3.0")]);
    sync_all(&movies).await.unwrap();
    assert!(diary(&app, "alice").await.is_empty());
    let (_, list) = call(&app, "bob", "GET", "/api/diary", None).await;
    let list: Vec<_> = list.as_array().unwrap().iter().map(|e| (e["title"].clone(), e["rating"].clone())).collect();
    assert_eq!(list, [(json!("Breaking Bad"), json!(6)), (json!("Breaking Bad"), json!(8))]);
}

async fn follow(app: &Router, user: &str, names: &str) -> Value {
    let (status, body) = call(app, user, "POST", "/api/letterboxd/people", Some(json!({ "names": names }))).await;
    assert_eq!(status, 200, "{body}");
    body
}

/// Titel und die Sterne dazu.
async fn rated(app: &Router, user: &str) -> Vec<(String, Vec<i64>)> {
    let (status, shown) = call(app, user, "GET", "/api/discover/people", None).await;
    assert_eq!(status, 200, "{shown}");
    let stars = |f: &Value| f["by"].as_array().unwrap().iter().map(|b| b["rating"].as_i64().unwrap()).collect();
    shown["films"].as_array().unwrap().iter().map(|f| (f["title"].as_str().unwrap().into(), stars(f))).collect()
}

/// Pflichttest: Wem jemand folgt, sieht nur er selbst.
#[tokio::test]
async fn zweiter_nutzer_sieht_nicht_wem_jemand_folgt() {
    let (feed, movies, app) = app("leute-isolation").await;
    feed.set(&[(1, "2026-01-02", "4.5")]);
    assert_eq!(follow(&app, "alice", "https://letterboxd.com/Anna/, niemand\nDave Vis").await, json!({ "added": 1, "unknown": ["Dave Vis", "niemand"] }));
    assert_eq!(rated(&app, "alice").await, [("Heat".into(), vec![9])]);
    // Ins Tagebuch kommt davon nichts.
    assert!(diary(&app, "alice").await.is_empty());

    assert_eq!(call(&app, "bob", "GET", "/api/letterboxd/people", None).await.1, json!([]));
    assert_eq!(call(&app, "bob", "GET", "/api/discover/people", None).await.1, json!({ "people": 0, "films": [], "problem": null }));
    assert_eq!(call(&app, "bob", "DELETE", "/api/letterboxd/people/anna", None).await.0, 404);

    // Folgen beide, bleibt beim Entfernen alles für den anderen. Erst danach ist es weg.
    follow(&app, "bob", "anna").await;
    assert_eq!(call(&app, "alice", "DELETE", "/api/letterboxd/people/anna", None).await.0, 204);
    assert_eq!((rated(&app, "alice").await.len(), rated(&app, "bob").await.len()), (0, 1));
    call(&app, "bob", "DELETE", "/api/letterboxd/people/anna", None).await;
    let left: i64 = sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM letterboxd_profiles) + (SELECT COUNT(*) FROM letterboxd_ratings)").fetch_one(&movies.kit.db).await.unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn bewertungen_der_leute_folgen_dem_feed() {
    let (feed, movies, app) = app("leute-feed").await;
    // Ohne Sterne ist es keine Bewertung, und bei zweien von derselben Person gilt die neuere.
    feed.set(&[(1, "2026-01-02", "4.5"), (2, "2026-01-05", "3.0"), (3, "2026-01-06", "")]);
    follow(&app, "alice", "anna\nalice_lb").await;
    assert_eq!(rated(&app, "alice").await, [("Heat".into(), vec![6, 6])]);
    // Fällt Letterboxd aus, bleibt das Alte stehen und der Grund steht dabei.
    feed.fail();
    people::sync_all(&movies).await.unwrap();
    assert_eq!(rated(&app, "alice").await, [("Heat".into(), vec![6, 6])]);
    let (_, list) = call(&app, "alice", "GET", "/api/letterboxd/people", None).await;
    assert!(list[0]["problem"].as_str().unwrap().contains("öffentlich"));
    // Dort gelöscht heißt auch hier weg.
    feed.set_film(950, &[(4, "2026-01-07", "5.0")]);
    people::sync_all(&movies).await.unwrap();
    let films = rated(&app, "alice").await;
    assert_eq!((films.len(), &films[0].1), (1, &vec![10, 10]));
    assert_eq!(call(&app, "alice", "GET", "/api/letterboxd/people", None).await.1[0]["problem"], Value::Null);
    let many: Vec<String> = (0..50).map(|i| format!("name{i}")).collect();
    assert_eq!(call(&app, "alice", "POST", "/api/letterboxd/people", Some(json!({ "names": many.join(",") }))).await.0, 400);
}

#[tokio::test]
async fn bewertungen_der_leute_gehen_ohne_tmdb() {
    let (feed, _, app) = app_with("leute-tmdb", UNREACHABLE.into()).await;
    feed.set(&[(1, "2026-01-02", "4.5")]);
    follow(&app, "alice", "anna").await;
    let (_, shown) = call(&app, "alice", "GET", "/api/discover/people", None).await;
    assert_eq!((&shown["films"][0]["title"], &shown["films"][0]["by"][0]["rating"]), (&json!("Ohne Titel"), &json!(9)));
    assert!(shown["problem"].as_str().unwrap().contains("TMDB"));
}

#[tokio::test]
async fn nachgetragenes_kommt_aus_dem_feed_nicht_doppelt() {
    let (feed, _, app) = app("feed-nachgetragen").await;
    log(&app, "2025", 8).await;
    feed.set(&[(1, "2025-03-02", "3.0"), (2, "2026-01-02", "4.0")]);
    assert_eq!(connect(&app, "alice").await.1["new"], 1);
    assert_eq!(diary(&app, "alice").await, [day("2026-01-02", 8), day("2025", 8)]);
}
