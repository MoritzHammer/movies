use axum::Router;
use bauhaus_kit::testing::call;
use serde_json::{json, Value};

use crate::testing::{app, app_with, UNREACHABLE};

async fn show(app: &Router, user: &str, path: &str) -> Value {
    let (status, found) = call(app, user, "GET", path, None).await;
    assert_eq!(status, 200, "{found}");
    found
}

/// Pflichttest für jeden Bereich: Die Listen sind gemeinsam, was man davon kennt, nicht.
#[tokio::test]
async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
    let (_, app) = app("entdecken-isolation").await;
    let entry = json!({ "kind": "film", "tmdb_id": 949, "season": null, "watched_on": "2026-01-02", "rating": 9 });
    assert_eq!(call(&app, "alice", "POST", "/api/diary", Some(entry)).await.0, 201);
    call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 950 }))).await;
    let list = show(&app, "alice", "/api/discover/lists/tmdb").await;
    let marks = |list: &Value| list["entries"].as_array().unwrap().iter().map(|e| (e["tmdb_id"].as_i64().unwrap(), e["rank"].as_i64().unwrap(), e["seen"] == true, e["watchlist"] == true, e["rating"].as_i64())).collect::<Vec<_>>();
    // Heat steht im nachgebauten TMDB auf jeder Seite und zählt nur einmal.
    assert_eq!(marks(&list), [(949, 1, true, false, Some(9)), (950, 2, false, true, None)]);
    assert_eq!(marks(&show(&app, "bob", "/api/discover/lists/tmdb").await), [(949, 1, false, false, None), (950, 2, false, false, None)]);

    // Gezogen wird nur, was man selbst nicht kennt.
    for path in ["/api/discover/genres/80", "/api/discover/surprise?quelle=tmdb"] {
        assert_eq!(call(&app, "alice", "GET", path, None).await.0, 400);
        assert_eq!(show(&app, "bob", &format!("{path}{}nicht=950", if path.contains('?') { '&' } else { '?' })).await["tmdb_id"], 949);
    }
}

#[tokio::test]
async fn feste_liste_mit_plakaten_und_auch_ohne_tmdb() {
    let (movies, app) = app("entdecken-liste").await;
    // Bis auf zwei gelten alle als frisch geholt, sonst fragt der Test das nachgebaute TMDB nach 98 unbekannten Filmen.
    sqlx::query("INSERT INTO list_titles (kind, tmdb_id, title, poster, fetched_at) VALUES ('film', 238, 'Alt', '/alt.jpg', '2020-01-01T00:00:00Z')").execute(&movies.kit.db).await.unwrap();
    let list = show(&app, "alice", "/api/discover/lists/oscar").await;
    let entries = list["entries"].as_array().unwrap();
    assert_eq!((entries.len(), &list["problem"], &entries[0]["year"]), (98, &Value::Null, &json!(2026)));
    let godfather = entries.iter().find(|e| e["tmdb_id"] == 238).unwrap();
    assert_eq!((&godfather["title"], &godfather["poster"]), (&json!("Der Pate (neu)"), &json!("/pate.jpg")));
    // Kennt TMDB einen Film nicht, reicht der Name aus der Liste.
    assert!(entries.iter().any(|e| e["title"] == "Casablanca" && e["poster"].is_null()));
    assert_eq!(call(&app, "alice", "GET", "/api/discover/lists/gibt-es-nicht", None).await.0, 404);

    let (_, off) = app_with("entdecken-ausfall", UNREACHABLE.into()).await;
    let list = show(&off, "alice", "/api/discover/lists/kritiker").await;
    assert_eq!((list["entries"].as_array().unwrap().len(), &list["entries"][1]["rank"]), (100, &json!(2)));
    assert!(list["problem"].as_str().unwrap().contains("nicht erreichbar"));
    assert_eq!(call(&off, "alice", "GET", "/api/discover/surprise", None).await.0, 502);
}

#[tokio::test]
async fn jahresfilter_fuer_feste_listen_und_tmdb() {
    let (movies, app) = app("entdecken-jahre").await;
    let count = async |path: &str| show(&app, "alice", &format!("/api/discover/lists/{path}")).await["entries"].as_array().unwrap().len();
    // TMDB filtert selbst, der Platz zählt dann innerhalb der Jahre.
    let list = show(&app, "alice", "/api/discover/lists/tmdb?von=2000").await;
    assert_eq!((list["entries"].as_array().unwrap().len(), &list["entries"][0]["tmdb_id"], &list["entries"][0]["rank"]), (1, &json!(950), &json!(1)));
    assert_eq!((count("tmdb?bis=1995").await, count("tmdb?von=1996&bis=2026").await), (1, 0));

    // Die Filme gelten als frisch geholt, es geht hier nur um die Jahre.
    sqlx::query("INSERT INTO list_titles (kind, tmdb_id, title) SELECT 'film', value ->> 'id', value ->> 'title' FROM json_each(?, '$.entries')").bind(include_str!("lists/regie.json")).execute(&movies.kit.db).await.unwrap();
    let list = show(&app, "alice", "/api/discover/lists/regie?von=1968&bis=1968").await;
    let entries = list["entries"].as_array().unwrap();
    assert!(!entries.is_empty() && entries.iter().all(|e| e["year"] == 1968));
    assert_eq!((count("regie").await, count("regie?von=2027").await), (104, 0));
    assert_eq!(count("regie?bis=1967").await + count("regie?von=1968").await, 104);

    for wrong in ["von=2020&bis=2010", "von=20", "bis=99999", "von=x"] {
        assert_eq!(call(&app, "alice", "GET", &format!("/api/discover/lists/regie?{wrong}"), None).await.0, 400, "{wrong}");
    }
    assert_eq!(show(&app, "alice", "/api/discover").await["oldest"], 1916);
}

#[tokio::test]
async fn ueberraschung_nennt_den_grund_und_prueft_die_quelle() {
    let (_, app) = app("entdecken-ziehen").await;
    let film = show(&app, "alice", "/api/discover/surprise?quelle=tmdb").await;
    assert_eq!(film["reason"], "Hoch bewertet bei TMDB");
    assert_eq!(call(&app, "alice", "GET", "/api/discover/surprise?quelle=x", None).await.0, 400);
    assert_eq!(call(&app, "alice", "GET", "/api/discover/genres/1", None).await.0, 404);
    let found = show(&app, "alice", "/api/discover").await;
    assert_eq!((found["lists"].as_array().unwrap().len(), &found["lists"][0]["id"]), (8, &json!("tmdb")));
}

#[tokio::test]
async fn ungenutzte_angaben_verschwinden_vor_der_frist_von_tmdb() {
    let (movies, _) = app("entdecken-frist").await;
    sqlx::query("INSERT INTO list_titles (kind, tmdb_id, title, fetched_at) VALUES ('film', 1, 'Alt', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-6 months')), ('film', 2, 'Neu', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-2 months'))")
        .execute(&movies.kit.db)
        .await
        .unwrap();
    crate::titles::refresh_old(&movies).await.unwrap();
    let left: Vec<String> = sqlx::query_scalar("SELECT title FROM list_titles").fetch_all(&movies.kit.db).await.unwrap();
    assert_eq!(left, ["Neu"]);
}
