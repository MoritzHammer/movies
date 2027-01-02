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
    upload_to(app, user, "/api/import", file.into()).await
}

/// Mehrere Dateien auf einmal, wie die Oberfläche sie schickt.
async fn upload_files(app: &Router, user: &str, files: &[(&str, &str)]) -> Value {
    let list = files.iter().map(|(name, text)| format!("%7B%22name%22:%22{name}%22,%22size%22:{}%7D", text.len())).collect::<Vec<_>>().join(",");
    let body: String = files.iter().map(|(_, text)| *text).collect();
    upload_to(app, user, &format!("/api/import?files=%5B{list}%5D"), body.into()).await
}

async fn upload_to(app: &Router, user: &str, path: &str, body: Vec<u8>) -> Value {
    let req = Request::post(path).header("remote-user", user).body(Body::from(body)).unwrap();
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
    assert_eq!((&preview["new"], &preview["unclear"][0]["name"], preview["unclear"][0]["candidates"].as_array().unwrap().len()), (&json!(0), &json!("Twin"), 3));
    let foreign = json!({ "choices": [{ "name": "Twin", "year": 2000, "kind": "film", "tmdb_id": 1 }] });
    assert_eq!(call(&app, "alice", "POST", "/api/import/confirm", Some(foreign)).await.0, 400);
    confirm(&app, "alice", json!([{ "name": "Twin", "year": 2000, "kind": "film", "tmdb_id": 949 }])).await;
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

const FILMS_HEAD: &str = "Date,Name,Year,Letterboxd URI\n";

#[tokio::test]
async fn einzelne_dateien_nacheinander_ergaenzen_sich() {
    let (_, app) = app("import-einzeln").await;
    let watched = format!("{FILMS_HEAD}2025-03-02,Heat,1995,https://boxd.it/h\n");
    let ratings = "Date,Name,Year,Letterboxd URI,Rating\n2025-03-02,Heat,1995,https://boxd.it/h,4.5\n";
    let diary_file = format!("{DIARY_HEAD}2025-03-02,Heat,1995,https://boxd.it/a,,,,2025-03-01\n");
    let reviews = "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Review,Tags,Watched Date\n2025-03-02,Heat,1995,https://boxd.it/a,,,Gut,,2025-03-01\n";
    let files = [("watchlist.csv", watched.as_str()), ("watched.csv", watched.as_str()), ("ratings.csv", ratings), ("diary.csv", diary_file.as_str()), ("reviews.csv", reviews)];
    // In jeder Reihenfolge steht am Ende dasselbe da, auch wenn alles noch einmal kommt.
    for (user, order) in [("alice", [0, 1, 2, 3, 4]), ("bob", [4, 3, 2, 1, 0]), ("carla", [2, 4, 0, 1, 3])] {
        for i in order.into_iter().chain(order) {
            upload_files(&app, user, &[files[i]]).await;
            confirm(&app, user, json!([])).await;
        }
        let (_, list) = call(&app, user, "GET", "/api/diary", None).await;
        assert_eq!(list.as_array().unwrap().len(), 1, "{user}");
        assert_eq!((&list[0]["watched_on"], &list[0]["rating"], &list[0]["note"]), (&json!("2025-03-01"), &json!(9), &json!("Gut")), "{user}");
        assert_eq!(call(&app, user, "GET", "/api/watchlist", None).await.1, json!([]), "{user}");
    }
}

#[tokio::test]
async fn beide_quellen_auf_einmal() {
    let (_, app) = app("import-beide").await;
    let diary_file = format!("{DIARY_HEAD}2025-03-02,Heat,1995,https://boxd.it/a,4.5,,,2025-03-01\n");
    let files = [("imdb.csv", IMDB), ("diary.csv", diary_file.as_str())];
    let preview = upload_files(&app, "alice", &files).await;
    assert_eq!((&preview["sources"], &preview["new"]), (&json!(["imdb", "letterboxd"]), &json!(1)));
    assert_eq!(preview["replaced"], json!([{ "title": "Heat", "before": 8, "after": 9 }]));
    confirm(&app, "alice", json!([])).await;
    let expected = [entry("Heat", "2025-03-01", 9), entry("Breaking Bad", "2021-01-01", 10)];
    assert_eq!(diary(&app, "alice").await, expected);
    let preview = upload_files(&app, "alice", &files).await;
    assert_eq!((&preview["new"], &preview["replaced"]), (&json!(0), &json!([])));

    // Unvollständig angekommen: nichts passiert.
    let req = Request::post("/api/import?files=%5B%7B%22name%22:%22a%22,%22size%22:99%7D%5D").header("remote-user", "alice").body(Body::from("kurz")).unwrap();
    assert_eq!(send(&app, req, "127.0.0.1").await.0, 400);
}

#[tokio::test]
async fn kritik_aendert_nichts_von_hand_geaendertes() {
    let (_, app) = app("import-kritik").await;
    upload(&app, "alice", letterboxd("2025-03-02,Heat,1995,https://boxd.it/a,4.5,,,2025-03-01\n", "")).await;
    confirm(&app, "alice", json!([])).await;
    let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
    let change = json!({ "watched_on": "2025-03-01", "rating": null, "note": null });
    call(&app, "alice", "PUT", &format!("/api/diary/{}", list[0]["id"]), Some(change)).await;
    let reviews = "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Review,Tags,Watched Date\n2025-03-02,Heat,1995,https://boxd.it/a,4.5,,Gut,,2025-03-01\n";
    let preview = upload_files(&app, "alice", &[("reviews.csv", reviews)]).await;
    assert_eq!((&preview["filled"], &preview["present"], &preview["notes"]), (&json!(0), &json!(1), &json!(0)));
}

#[tokio::test]
async fn serien_aus_letterboxd_kommen_nach_dem_auslassen_ohne_dubletten() {
    let (_, app) = app("import-serien").await;
    // Unklar und ausgelassen: Nur „Heat“ kommt an.
    let zip = letterboxd("2025-03-02,Heat,1995,https://boxd.it/a,4,,,2025-03-01\n2025-04-02,Twin,2000,https://boxd.it/t,5,,,2025-04-01\n", "");
    let preview = upload(&app, "alice", zip.clone()).await;
    let kinds: Vec<&Value> = preview["unclear"][0]["candidates"].as_array().unwrap().iter().map(|c| &c["kind"]).collect();
    assert!(kinds.contains(&&json!("film")) && kinds.contains(&&json!("serie")), "{kinds:?}");
    confirm(&app, "alice", json!([])).await;
    // Beim zweiten Mal als Serie bestätigt.
    upload(&app, "alice", zip.clone()).await;
    confirm(&app, "alice", json!([{ "name": "Twin", "year": 2000, "kind": "serie", "tmdb_id": 1396 }])).await;
    let expected = [entry("Breaking Bad", "2025-04-01", 10), entry("Heat", "2025-03-01", 8)];
    assert_eq!(diary(&app, "alice").await, expected);
    let preview = upload(&app, "alice", zip).await;
    assert_eq!((&preview["new"], &preview["present"], &preview["unclear"]), (&json!(0), &json!(2), &json!([])));
    // Eine eindeutige Serie braucht keine Rückfrage.
    upload(&app, "bob", letterboxd("", "2025-03-02,Breaking Bad,2008,https://boxd.it/b,5\n")).await;
    confirm(&app, "bob", json!([])).await;
    assert_eq!(diary(&app, "bob").await, [entry("Breaking Bad", "2025-03-02", 10)]);
}

#[tokio::test]
async fn imdb_watchlist_und_was_seitdem_gesehen_wurde() {
    let (_, app) = app("import-imdb-watchlist").await;
    let list = "Position,Const,Created,Modified,Description,Title,Title Type,Year,Your Rating,Date Rated\n1,tt0113277,2024-05-01,2024-05-01,,Heat,Movie,1995,,\n2,tt0903747,2024-05-01,2024-05-01,,Breaking Bad,TV Series,2008,,\n";
    assert_eq!(upload(&app, "alice", list).await["watchlist"], 2);
    confirm(&app, "alice", json!([])).await;
    assert_eq!(upload(&app, "alice", list).await["present"], 2);
    // Vor dem Vormerken gesehen: Der Titel soll offenbar noch einmal drankommen. Danach: erledigt.
    let ratings = "Const,Your Rating,Date Rated,Title,Title Type,Year\ntt0113277,8,2020-05-01,Heat,Movie,1995\ntt0903747,9,2025-01-01,Breaking Bad,TV Series,2008\n";
    assert_eq!(upload(&app, "alice", ratings).await["seen"], 1);
    confirm(&app, "alice", json!([])).await;
    let (_, left) = call(&app, "alice", "GET", "/api/watchlist", None).await;
    assert_eq!(left.as_array().unwrap().iter().map(|t| &t["title"]).collect::<Vec<_>>(), [&json!("Heat")]);
}

#[tokio::test]
async fn entferntes_und_berichtigtes_kommt_nicht_zurueck() {
    let (_, app) = app("import-korrektur").await;
    let zip = letterboxd("2025-03-02,Heat,1995,https://boxd.it/a,4,,,2025-03-01\n", "2025-03-02,Heat,1995,https://boxd.it/h,4\n");
    for user in ["alice", "bob", "carol", "dave"] {
        upload(&app, user, zip.clone()).await;
        confirm(&app, user, json!([])).await;
    }
    // Alice entfernt den Titel, Bob berichtigt ihn, Carol löscht nur den einen Eintrag, Dave hat ihn doch nicht gesehen.
    let mine = "/api/titles/film/949/mine";
    assert_eq!(call(&app, "alice", "DELETE", mine, None).await.0, 204);
    assert_eq!(call(&app, "bob", "PUT", mine, Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await.0, 204);
    let id = call(&app, "carol", "GET", "/api/diary", None).await.1[0]["id"].clone();
    assert_eq!(call(&app, "carol", "DELETE", &format!("/api/diary/{id}"), None).await.0, 204);
    assert_eq!(call(&app, "dave", "POST", &format!("{mine}/tidy"), Some(json!({ "watchlist": true }))).await.0, 200);
    let imdb = "Const,Your Rating,Date Rated,Title,Title Type,Year\ntt0113277,8,2020-05-01,Heat,Movie,1995\n";
    for (user, expected) in [("alice", vec![]), ("bob", vec![entry("Breaking Bad", "2025-03-01", 8)]), ("carol", vec![]), ("dave", vec![])] {
        for file in [zip.clone(), imdb.as_bytes().to_vec()] {
            let preview = upload(&app, user, file).await;
            assert_eq!((&preview["new"], preview["removed"] != 0), (&json!(0), user != "bob"), "{user}: {preview}");
            confirm(&app, user, json!([])).await;
            assert_eq!(diary(&app, user).await, expected, "{user}");
        }
    }
    assert_eq!(call(&app, "dave", "GET", "/api/watchlist", None).await.1[0]["title"], "Heat");
}

#[tokio::test]
async fn von_der_watchlist_genommenes_bleibt_weg() {
    let (_, app) = app("import-watchlist-weg").await;
    let zip = zip_file(&[("watchlist.csv", "Date,Name,Year,Letterboxd URI\n2025-03-05,Heat,1995,https://boxd.it/h\n")]);
    upload(&app, "alice", zip.clone()).await;
    confirm(&app, "alice", json!([])).await;
    let id = call(&app, "alice", "GET", "/api/watchlist", None).await.1[0]["id"].clone();
    assert_eq!(call(&app, "alice", "DELETE", &format!("/api/watchlist/{id}"), None).await.0, 204);
    let preview = upload(&app, "alice", zip).await;
    assert_eq!((&preview["watchlist"], &preview["removed"]), (&json!(0), &json!(1)));
}

#[tokio::test]
async fn angefangener_film_ist_nach_dem_import_gesehen() {
    let (_, app) = app("import-angefangen").await;
    call(&app, "alice", "PUT", "/api/watchlist/position", Some(json!({ "kind": "film", "tmdb_id": 949, "minute": 45 }))).await;
    let today = call(&app, "alice", "GET", "/api/watchlist", None).await.1[0]["added_on"].as_str().unwrap().to_string();
    let file = format!("Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n{today},Heat,1995,https://boxd.it/1,4,,,{today}\n");
    assert_eq!(upload(&app, "alice", zip_file(&[("diary.csv", &file)])).await["seen"], 1);
    confirm(&app, "alice", json!([])).await;
    assert_eq!(call(&app, "alice", "GET", "/api/watchlist", None).await.1, json!([]));
}

/// „2024“ von Hand nachgetragen und der genaue Tag in der Datei sind dieselbe Sichtung, aber nur eine.
#[tokio::test]
async fn nachgetragenes_wird_durch_den_import_nicht_doppelt() {
    let (_, app) = app("import-nachgetragen").await;
    call(&app, "alice", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2024", "rating": 8 }))).await;
    let zip = letterboxd("2024-03-02,Heat,1995,https://boxd.it/a,4.5,,,2024-03-01\n2024-07-02,Heat,1995,https://boxd.it/b,5,Yes,,2024-07-01\n", "");
    let expected = [entry("Heat", "2024-07-01", 10), entry("Heat", "2024", 8)];
    for _ in 0..2 {
        upload(&app, "alice", zip.clone()).await;
        confirm(&app, "alice", json!([])).await;
        assert_eq!(diary(&app, "alice").await, expected);
    }
}
