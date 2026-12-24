use std::time::Duration;

use axum::{body::Body, http::Request, Router};
use bauhaus_kit::testing::{call, send};
use serde_json::{json, Value};

use crate::testing::{app, app_with, zip_file, UNREACHABLE};

const IMDB: &str = "Const,Your Rating,Date Rated,Title,Title Type,Year\n\
    tt0113277,8,2020-05-01,Heat,Movie,1995\n\
    tt0903747,10,2021-01-01,Breaking Bad,TV Series,2008\n\
    tt0959621,8,2021-01-01,Pilot,TV Episode,2008\n\
    tt9999999,5,2021-01-01,Unbekannt,Movie,2001\n";
const DIARY_HEAD: &str = "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n";

fn letterboxd(diary: &str, ratings: &str) -> Vec<u8> {
    zip_file(&[("diary.csv", &format!("{DIARY_HEAD}{diary}")), ("ratings.csv", &format!("Date,Name,Year,Letterboxd URI,Rating\n{ratings}"))])
}

/// Lädt hoch und wartet auf die Vorschau.
async fn upload(app: &Router, user: &str, file: impl Into<Vec<u8>>) -> Value {
    let req = Request::post("/api/import").header("remote-user", user).body(Body::from(file.into())).unwrap();
    let (status, body) = send(app, req, "127.0.0.1").await;
    assert_eq!(status, 204, "{body}");
    for _ in 0..200 {
        let (_, state) = call(app, user, "GET", "/api/import", None).await;
        if state["status"] != "running" {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("Import wird nicht fertig");
}

async fn confirm(app: &Router, user: &str, choices: Value) -> Value {
    let (status, body) = call(app, user, "POST", "/api/import/confirm", Some(json!({ "choices": choices }))).await;
    assert_eq!(status, 200, "{body}");
    body
}

async fn diary(app: &Router, user: &str) -> Vec<(String, String, Option<i64>)> {
    let (_, list) = call(app, user, "GET", "/api/diary", None).await;
    let text = |v: &Value| v.as_str().unwrap().to_string();
    list.as_array().unwrap().iter().map(|e| (text(&e["title"]), text(&e["watched_on"]), e["rating"].as_i64())).collect()
}

fn entry(title: &str, date: &str, rating: i64) -> (String, String, Option<i64>) {
    (title.into(), date.into(), Some(rating))
}

/// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
#[tokio::test]
async fn zweiter_nutzer_sieht_den_import_nicht() {
    let (_, app) = app("import-isolation").await;
    assert_eq!(upload(&app, "alice", IMDB).await["status"], "ready");
    assert_eq!(call(&app, "bob", "GET", "/api/import", None).await.1, json!({ "status": "none" }));
    assert_eq!(call(&app, "bob", "POST", "/api/import/confirm", Some(json!({ "choices": [] }))).await.0, 409);
    assert_eq!(call(&app, "bob", "DELETE", "/api/import", None).await.0, 204);
    assert_eq!(call(&app, "alice", "GET", "/api/import", None).await.1["status"], "ready");
    // Bobs Eintrag bleibt, auch wenn Alice Letterboxd importiert.
    upload(&app, "bob", IMDB).await;
    confirm(&app, "bob", json!([])).await;
    upload(&app, "alice", letterboxd("2025-03-02,Heat,1995,https://boxd.it/a,4.5,,,2025-03-01\n", "")).await;
    confirm(&app, "alice", json!([])).await;
    assert_eq!(diary(&app, "bob").await, [entry("Breaking Bad", "2021-01-01", 10), entry("Heat", "2020-05-01", 8)]);
}

#[tokio::test]
async fn letterboxd_ersetzt_imdb_und_serien_bleiben() {
    let (_, app) = app("import-ersetzen").await;
    let preview = upload(&app, "alice", IMDB).await;
    assert_eq!((&preview["new"], &preview["skipped"], &preview["missing"]), (&json!(2), &json!(1), &json!([{ "name": "Unbekannt", "year": 2001 }])));
    assert!(diary(&app, "alice").await.is_empty(), "Die Vorschau ändert nichts");
    assert_eq!(confirm(&app, "alice", json!([])).await["new"], 2);

    let zip = letterboxd("2025-03-02,Heat,1995,https://boxd.it/a,4.5,,,2025-03-01\n2025-07-02,Heat,1995,https://boxd.it/b,5,Yes,,2025-07-01\n", "");
    let preview = upload(&app, "alice", zip.clone()).await;
    assert_eq!((&preview["new"], &preview["replaced"]), (&json!(0), &json!([{ "title": "Heat", "before": 8, "after": 10 }])));
    confirm(&app, "alice", json!([])).await;
    let expected = [entry("Heat", "2025-07-01", 10), entry("Heat", "2025-03-01", 9), entry("Breaking Bad", "2021-01-01", 10)];
    assert_eq!(diary(&app, "alice").await, expected);

    // Beide noch einmal, auch in anderer Reihenfolge: nichts Neues.
    for file in [zip.clone(), IMDB.into(), zip] {
        let preview = upload(&app, "alice", file).await;
        assert_eq!((&preview["new"], &preview["replaced"], &preview["present"]), (&json!(0), &json!([]), &json!(2)));
        confirm(&app, "alice", json!([])).await;
        assert_eq!(diary(&app, "alice").await, expected);
    }
}

#[tokio::test]
async fn von_hand_eingetragenes_bleibt() {
    let (_, app) = app("import-hand").await;
    upload(&app, "alice", IMDB).await;
    confirm(&app, "alice", json!([])).await;
    // Der importierte Eintrag wird geändert und gilt damit als eigener.
    let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
    let change = json!({ "watched_on": "2020-05-01", "rating": 3, "note": "neu bewertet" });
    assert_eq!(call(&app, "alice", "PUT", &format!("/api/diary/{}", list[1]["id"]), Some(change)).await.0, 204);
    let expected = [entry("Breaking Bad", "2021-01-01", 10), entry("Heat", "2020-05-01", 3)];
    for file in [letterboxd("", "2025-03-02,Heat,1995,https://boxd.it/h,4.5\n"), letterboxd("2020-05-02,Heat,1995,https://boxd.it/a,4.5,,,2020-05-01\n", ""), IMDB.into()] {
        upload(&app, "alice", file).await;
        confirm(&app, "alice", json!([])).await;
        assert_eq!(diary(&app, "alice").await, expected);
    }
}

#[tokio::test]
async fn bewertung_ohne_tag_uebernimmt_das_fruehere_datum() {
    let (_, app) = app("import-ohne-tag").await;
    upload(&app, "alice", IMDB).await;
    confirm(&app, "alice", json!([])).await;
    upload(&app, "alice", letterboxd("", "2025-03-02,Heat,1995,https://boxd.it/h,4.5\n")).await;
    confirm(&app, "alice", json!([])).await;
    assert_eq!(diary(&app, "alice").await[1], entry("Heat", "2020-05-01", 9));
    // Später kommt der Film ins Tagebuch von Letterboxd, ohne Sterne: Die Bewertung bleibt.
    upload(&app, "alice", letterboxd("2025-08-02,Heat,1995,https://boxd.it/a,,,,2025-08-01\n", "")).await;
    confirm(&app, "alice", json!([])).await;
    assert_eq!(diary(&app, "alice").await, [entry("Heat", "2025-08-01", 9), entry("Breaking Bad", "2021-01-01", 10)]);
}

#[tokio::test]
async fn unklares_wird_einmal_gefragt() {
    let (_, app) = app("import-unklar").await;
    let zip = letterboxd("2025-03-02,Twin,2000,https://boxd.it/t,4,,,2025-03-01\n", "");
    let preview = upload(&app, "alice", zip.clone()).await;
    assert_eq!((&preview["new"], &preview["unclear"][0]["name"], preview["unclear"][0]["candidates"].as_array().unwrap().len()), (&json!(0), &json!("Twin"), 2));
    let foreign = json!({ "choices": [{ "name": "Twin", "year": 2000, "tmdb_id": 1 }] });
    assert_eq!(call(&app, "alice", "POST", "/api/import/confirm", Some(foreign)).await.0, 400);
    confirm(&app, "alice", json!([{ "name": "Twin", "year": 2000, "tmdb_id": 949 }])).await;
    assert_eq!(diary(&app, "alice").await, [entry("Heat", "2025-03-01", 8)]);
    let preview = upload(&app, "alice", zip).await;
    assert_eq!((&preview["unclear"], &preview["present"]), (&json!([]), &json!(1)));
}

#[tokio::test]
async fn watchlist_ohne_gesehenes() {
    let (_, app) = app("import-watchlist").await;
    let list = "Date,Name,Year,Letterboxd URI\n2025-03-05,Heat,1995,https://boxd.it/h\n";
    assert_eq!(upload(&app, "alice", zip_file(&[("watchlist.csv", list)])).await["watchlist"], 1);
    confirm(&app, "alice", json!([])).await;
    assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1[0]["title"], "Heat");
    assert_eq!(upload(&app, "alice", zip_file(&[("watchlist.csv", list)])).await["present"], 1);
    upload(&app, "bob", IMDB).await;
    confirm(&app, "bob", json!([])).await;
    assert_eq!(upload(&app, "bob", zip_file(&[("watchlist.csv", list)])).await["watchlist"], 0);
}

#[tokio::test]
async fn ausfall_von_tmdb_aendert_nichts() {
    let (_, app) = app_with("import-ausfall", UNREACHABLE.into()).await;
    let state = upload(&app, "alice", IMDB).await;
    assert_eq!(state["status"], "failed");
    assert!(state["message"].as_str().unwrap().contains("nicht erreichbar"));
    assert_eq!(call(&app, "alice", "POST", "/api/import/confirm", Some(json!({ "choices": [] }))).await.0, 409);
    assert!(diary(&app, "alice").await.is_empty());
}
