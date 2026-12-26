use axum::Router;
use bauhaus_kit::testing::call;
use serde_json::{json, Value};

use super::*;
use crate::testing::{app, jellyfin_login, UNREACHABLE};

async fn show(app: &Router, user: &str, path: &str) -> Value {
    let (status, found) = call(app, user, "GET", path, None).await;
    assert_eq!(status, 200, "{found}");
    found
}

async fn mark(app: &Router, user: &str) {
    for (kind, id) in [("film", 949), ("film", 950), ("serie", 1396)] {
        assert!(call(app, user, "POST", "/api/watchlist", Some(json!({ "kind": kind, "tmdb_id": id }))).await.0 < 300);
    }
}

async fn token(app: &Movies) -> Option<String> {
    sqlx::query_scalar("SELECT token FROM jellyfin_accounts").fetch_one(&app.kit.db).await.unwrap()
}

/// Pflichttest für jeden Bereich: Jeder sieht nur, was sein eigenes Konto dort sehen darf.
#[tokio::test]
async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
    let (_, app) = app("jellyfin-isolation").await;
    mark(&app, "alice").await;
    mark(&app, "bob").await;
    jellyfin_login(&app, "alice", "Alice").await;
    let off = json!({ "connected": false, "titles": [], "problem": null });
    assert_eq!(show(&app, "bob", "/api/jellyfin").await["name"], Value::Null);
    assert_eq!(show(&app, "bob", "/api/jellyfin/watchlist").await, off);
    assert_eq!(show(&app, "bob", "/api/titles/film/949").await["jellyfin"], false);

    jellyfin_login(&app, "bob", "Bob").await;
    let own = json!([{ "kind": "film", "tmdb_id": 949 }, { "kind": "serie", "tmdb_id": 1396 }]);
    assert_eq!(show(&app, "alice", "/api/jellyfin/watchlist").await["titles"], own);
    assert_eq!(show(&app, "bob", "/api/jellyfin/watchlist").await["titles"], json!([{ "kind": "film", "tmdb_id": 950 }]));
    assert_eq!(show(&app, "alice", "/api/titles/film/949").await["jellyfin"], true);

    assert_eq!(call(&app, "bob", "DELETE", "/api/jellyfin", None).await.0, 204);
    assert_eq!(show(&app, "bob", "/api/jellyfin/watchlist").await, off);
    assert_eq!(show(&app, "alice", "/api/jellyfin/watchlist").await["titles"], own);
}

#[tokio::test]
async fn passwort_und_token_bleiben_auf_dem_server() {
    let (movies, app) = app("jellyfin-geheim").await;
    let (status, wrong) = call(&app, "alice", "POST", "/api/jellyfin", Some(json!({ "username": "Alice", "password": "falsch-1" }))).await;
    assert_eq!(status, 400);
    assert!(!wrong.to_string().contains("falsch-1"));
    assert_eq!(call(&app, "alice", "POST", "/api/jellyfin", Some(json!({ "username": " ", "password": "x" }))).await.0, 400);
    let (_, answer) = call(&app, "alice", "POST", "/api/jellyfin", Some(json!({ "username": "Alice", "password": "geheim" }))).await;
    assert_eq!((&answer["name"], &answer["films"], &answer["shows"]), (&json!("Alice"), &json!(1), &json!(1)));
    assert_eq!(token(&movies).await.unwrap(), "token-a1");
    for text in [answer, show(&app, "alice", "/api/jellyfin").await, show(&app, "alice", "/api/jellyfin/watchlist").await, show(&app, "alice", "/api/news").await] {
        assert!(!text.to_string().contains("token-") && !text.to_string().contains("geheim"), "{text}");
    }
    let stored: String = sqlx::query_scalar("SELECT json_array(account_id, name, device, token, library_at) FROM jellyfin_accounts").fetch_one(&movies.kit.db).await.unwrap();
    assert!(!stored.contains("geheim"));
}

#[tokio::test]
async fn abgelaufenes_wird_vergessen_und_der_alte_bestand_bleibt() {
    let (mut movies, app) = app("jellyfin-ablauf").await;
    mark(&app, "alice").await;
    jellyfin_login(&app, "alice", "Alice").await;
    let user = CurrentUser { id: sqlx::query_scalar("SELECT id FROM users").fetch_one(&movies.kit.db).await.unwrap(), username: "alice".into(), display_name: None };

    // Nicht erreichbar: Der Token bleibt, der Stand auch.
    let good = movies.jellyfin.replace(Arc::new(Accounts::test(UNREACHABLE)));
    sqlx::query("UPDATE jellyfin_accounts SET library_at = '2020-01-01T00:00:00Z'").execute(&movies.kit.db).await.unwrap();
    let Json(found) = watchlist(State(movies.clone()), user.clone()).await.unwrap();
    assert_eq!((found.titles.len(), found.problem.as_deref()), (2, Some("Jellyfin ist gerade nicht erreichbar.")));
    assert!(token(&movies).await.is_some());

    // Dort abgemeldet: Der Token ist weg, und niemand klopft damit weiter an.
    movies.jellyfin = good;
    sqlx::query("UPDATE jellyfin_accounts SET token = 'alt'").execute(&movies.kit.db).await.unwrap();
    let found = show(&app, "alice", "/api/jellyfin/watchlist").await;
    assert_eq!((found["titles"].as_array().unwrap().len(), &found["connected"]), (2, &json!(true)));
    assert!(found["problem"].as_str().unwrap().contains("gilt nicht mehr"));
    assert_eq!(token(&movies).await, None);
    assert!(show(&app, "alice", "/api/news").await["problem"].is_string());

    jellyfin_login(&app, "alice", "Alice").await;
    assert_eq!(show(&app, "alice", "/api/jellyfin").await["problem"], Value::Null);
    assert_eq!(call(&app, "alice", "POST", "/api/jellyfin/sync", None).await.0, 200);
}

#[tokio::test]
async fn ohne_adresse_gibt_es_nichts() {
    let (mut movies, app) = app("jellyfin-aus").await;
    jellyfin_login(&app, "alice", "Alice").await;
    movies.jellyfin = None;
    let user = CurrentUser { id: sqlx::query_scalar("SELECT id FROM users").fetch_one(&movies.kit.db).await.unwrap(), username: "alice".into(), display_name: None };
    assert!(state(State(movies.clone()), user.clone()).await.unwrap().0.is_none());
    assert!(!watchlist(State(movies.clone()), user.clone()).await.unwrap().connected);
    assert!(!has(&movies, &user, Kind::Film, 949).await.unwrap());
    assert!(matches!(sync(State(movies), user).await, Err(AppError::NotFound)));
}
