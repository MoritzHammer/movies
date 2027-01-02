use axum::Router;
use bauhaus_kit::testing::{call, call_ext};
use serde_json::{json, Value};

use super::draw::{pick, Candidate, Source};
use crate::testing::app;

/// Alice legt die Gruppe an, die anderen sagen zu oder sind nur eingeladen.
async fn group(app: &Router, members: &[&str], invited: &[&str]) -> i64 {
    for name in members.iter().chain(invited) {
        call(app, name, "GET", "/api/groups", None).await;
    }
    let (_, all) = call(app, "alice", "GET", "/api/groups", None).await;
    let ids: Vec<&Value> = all["people"].as_array().unwrap().iter().filter(|p| members.iter().chain(invited).any(|n| p["name"] == **n)).map(|p| &p["id"]).collect();
    let (_, made) = call(app, "alice", "POST", "/api/groups", Some(json!({ "name": "Filmabend", "invite": ids }))).await;
    for name in members {
        assert_eq!(call(app, name, "POST", &format!("/api/groups/{}/join", made["id"]), None).await.0, 204);
    }
    made["id"].as_i64().unwrap()
}

async fn start(app: &Router, body: Value) -> i64 {
    let (status, made) = call(app, "alice", "POST", "/api/rounds", Some(body)).await;
    assert_eq!(status, 200, "{made}");
    made["id"].as_i64().unwrap()
}

async fn round(app: &Router, user: &str, id: i64) -> Value {
    let (status, shown) = call(app, user, "GET", &format!("/api/rounds/{id}"), None).await;
    assert_eq!(status, 200);
    shown
}

async fn put(app: &Router, user: &str, id: i64, what: &str, body: Value) -> u16 {
    call(app, user, "PUT", &format!("/api/rounds/{id}/{what}"), Some(body)).await.0
}

async fn genres(app: &Router, user: &str, id: i64, genres: Value) -> u16 {
    put(app, user, id, "genres", json!({ "genres": genres })).await
}

async fn vote(app: &Router, user: &str, id: i64, film: i64, yes: Value) -> u16 {
    put(app, user, id, "vote", json!({ "tmdb_id": film, "yes": yes })).await
}

async fn has(app: &Router, user: &str, services: Value) {
    assert_eq!(call(app, user, "PUT", "/api/streaming/services", Some(json!({ "ids": services }))).await.0, 204);
}

fn films(round: &Value) -> Vec<i64> {
    round["films"].as_array().unwrap().iter().map(|f| f["tmdb_id"].as_i64().unwrap()).collect()
}

/// Pflichttest: Fremde und nur Eingeladene sehen und ändern nichts, weder in Gruppen noch bei Gast und allein.
#[tokio::test]
async fn nur_wer_dazugehoert_macht_mit() {
    let (_, app) = app("rounds-fremd").await;
    let group = group(&app, &["bob"], &["carl"]).await;
    let shared = start(&app, json!({ "kind": "film", "group_id": group })).await;
    let guest = start(&app, json!({ "kind": "film", "guest": true })).await;
    let alone = start(&app, json!({ "kind": "film" })).await;
    genres(&app, "alice", shared, json!([])).await;
    genres(&app, "alice", guest, json!([])).await;
    assert_eq!(genres(&app, "alice", alone, json!([])).await, 204);
    for (user, rounds) in [("carl", vec![shared, guest, alone]), ("dora", vec![shared, guest, alone]), ("bob", vec![guest, alone])] {
        for id in rounds {
            for (method, what, body) in [
                ("GET", "", None), ("DELETE", "", None), ("PUT", "/genres", Some(json!({ "genres": [] }))), ("POST", "/draw", None),
                ("PUT", "/vote", Some(json!({ "tmdb_id": 949, "yes": true }))), ("PUT", "/stop", Some(json!({ "stopped": true }))),
            ] {
                assert_eq!(call(&app, user, method, &format!("/api/rounds/{id}{what}"), body).await.0, 404, "{user}: {method} {id}{what}");
            }
        }
    }
    for user in ["carl", "dora"] {
        assert_eq!(call(&app, user, "POST", "/api/rounds", Some(json!({ "kind": "film", "group_id": group }))).await.0, 404);
        assert_eq!(call(&app, user, "GET", "/api/news", None).await.1["rounds"], json!([]));
        assert_eq!(call(&app, user, "GET", "/api/rounds/guest", None).await.1, json!(null));
    }
    // Entscheidungen sieht nur, wer sie getroffen hat.
    genres(&app, "bob", shared, json!([])).await;
    assert_eq!(vote(&app, "alice", shared, 949, json!(true)).await, 204);
    assert_eq!(call(&app, "alice", "GET", "/api/decisions", None).await.1[0]["title"], "Heat");
    assert_eq!(call(&app, "bob", "GET", "/api/decisions", None).await.1, json!([]));
    assert_eq!(call(&app, "bob", "DELETE", "/api/decisions/film/949", None).await.0, 404);
    assert_eq!(call(&app, "alice", "GET", "/api/decisions", None).await.1.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn alle_waehlen_wischen_und_sehen_die_ueberschneidung() {
    let (_, app) = app("rounds").await;
    let group = group(&app, &["bob"], &[]).await;
    let body = json!({ "kind": "film", "group_id": group });
    // Netflix hat nur Bob. Für einen gemeinsamen Abend reicht das.
    has(&app, "bob", json!([8, 1796])).await;
    let id = start(&app, body.clone()).await;
    assert_eq!(start(&app, body).await, id, "wer gleichzeitig tippt, landet in derselben Runde");
    assert_eq!(call(&app, "bob", "GET", "/api/news", None).await.1["rounds"], json!([{ "id": id, "kind": "film", "group": "Filmabend", "started_by": "alice" }]));
    assert_eq!(call(&app, "bob", "GET", &format!("/api/groups/{group}"), None).await.1["round"], id);

    assert_eq!(genres(&app, "alice", id, json!([1])).await, 400);
    assert_eq!(put(&app, "alice", id, "genres", json!({ "genres": [80], "size": 11 })).await, 400);
    assert_eq!(put(&app, "alice", id, "genres", json!({ "genres": [80], "size": 20 })).await, 204);
    let waiting = round(&app, "alice", id).await;
    assert_eq!((&waiting["drawn"], &waiting["mine"], &waiting["films"], &waiting["size"]), (&json!(false), &json!([80]), &json!([]), &json!(20)));
    assert_eq!(waiting["people"][1], json!({ "name": "bob", "me": false, "picked": false, "done": false }));
    // Anzahl und Kaufen bestimmt, wer angefangen hat.
    assert_eq!(put(&app, "bob", id, "genres", json!({ "genres": [18], "size": 50, "buy": true })).await, 204);

    let drawn = round(&app, "alice", id).await;
    // „Heat“ passt zu beiden und steht vorn. „Bald“ gibt es nur als Drama.
    assert_eq!((films(&drawn), &drawn["anywhere"], &drawn["size"], &drawn["buy"]), (vec![949, 950], &json!(false), &json!(20), &json!(false)));
    assert_eq!(drawn["films"][0]["places"], json!([{ "name": "Netflix", "mine": false, "others": ["bob"] }]));
    assert_eq!((&drawn["films"][0]["imdb"], &drawn["films"][0]["shops"]), (&json!(8.3), &json!([])));

    assert_eq!(vote(&app, "alice", id, 1, json!(true)).await, 404);
    for film in [949, 950] {
        assert_eq!(vote(&app, "alice", id, film, json!(true)).await, 204);
    }
    // Bob erfährt noch nichts, denn er ist nicht fertig.
    assert_eq!(vote(&app, "bob", id, 949, json!(true)).await, 204);
    let bob = round(&app, "bob", id).await;
    assert_eq!((&bob["people"][1]["done"], &bob["films"][0]["yes"], &bob["films"][0]["vote"]), (&json!(true), &json!(null), &json!(true)));
    assert_eq!(round(&app, "alice", id).await["films"][0]["yes"], 1, "halb fertig zählt noch nicht");
    // Bob hört nach dem ersten Film auf.
    assert_eq!(put(&app, "bob", id, "stop", json!({ "stopped": true })).await, 204);
    let bob = round(&app, "bob", id).await;
    assert_eq!((&bob["films"][0]["yes"], &bob["films"][1]["yes"], &bob["films"][1]["vote"]), (&json!(2), &json!(1), &json!(null)));
    assert_eq!(call(&app, "bob", "GET", "/api/news", None).await.1["rounds"], json!([]));
    // Und macht doch weiter.
    assert_eq!(put(&app, "bob", id, "stop", json!({ "stopped": false })).await, 204);
    assert_eq!(round(&app, "bob", id).await["people"][0]["done"], false);
    assert_eq!(vote(&app, "bob", id, 950, json!(false)).await, 204);
    assert_eq!(round(&app, "bob", id).await["people"][0]["done"], true);

    // Eine neue Runde beendet die alte und nennt den Weg dorthin.
    let next = start(&app, json!({ "kind": "serie", "group_id": group, "replaces": id })).await;
    assert_eq!(round(&app, "bob", id).await, json!({ "over": true, "group_id": group, "next": next }));
    assert_eq!(vote(&app, "bob", id, 950, json!(true)).await, 400);
    assert_eq!((&round(&app, "bob", next).await["mine"], &round(&app, "bob", next).await["kind"]), (&json!(null), &json!("serie")));
}

#[tokio::test]
async fn ohne_die_anderen_beginnen_und_spaeter_dazukommen() {
    let (movies, app) = app("rounds-spaeter").await;
    let group = group(&app, &["bob", "carl"], &[]).await;
    let body = json!({ "kind": "film", "group_id": group });
    // Was einer gesehen hat, kommt nicht.
    call(&app, "bob", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 950, "watched_on": "2026-01-02" }))).await;
    let id = start(&app, body.clone()).await;
    let draw = async |user: &str| call(&app, user, "POST", &format!("/api/rounds/{id}/draw"), None).await.0;
    assert_eq!(draw("alice").await, 400, "erst Genres wählen");
    genres(&app, "alice", id, json!([])).await;
    genres(&app, "bob", id, json!([])).await;
    assert_eq!((draw("alice").await, draw("bob").await), (204, 204));
    let alice = round(&app, "alice", id).await;
    assert_eq!((films(&alice), &alice["anywhere"]), (vec![949], &json!(true)));

    // Carl sieht die Filme erst, wenn er mitmacht, und dann dieselben.
    assert_eq!(round(&app, "carl", id).await["films"], json!([]));
    assert_eq!(vote(&app, "carl", id, 949, json!(true)).await, 404);
    assert_eq!(genres(&app, "carl", id, json!([27])).await, 204);
    assert_eq!(films(&round(&app, "carl", id).await), [949]);
    for user in ["alice", "bob", "carl"] {
        vote(&app, user, id, 949, json!(true)).await;
    }
    assert_eq!(round(&app, "alice", id).await["films"][0]["yes"], 3);
    // Wer geht, zählt nicht mehr.
    call(&app, "carl", "POST", &format!("/api/groups/{group}/leave"), None).await;
    let alice = round(&app, "alice", id).await;
    assert_eq!((&alice["films"][0]["yes"], alice["people"].as_array().unwrap().len()), (&json!(2), 2));

    // Abgelaufen ist die Runde von selbst vorbei, und eine neue kann beginnen.
    sqlx::query("UPDATE rounds SET expires_at = '2026-01-01T00:00:00Z'").execute(&movies.kit.db).await.unwrap();
    assert_eq!(round(&app, "alice", id).await, json!({ "over": true, "group_id": group, "next": null }));
    assert_ne!(start(&app, body).await, id);
}

/// Mit dem Haken fehlt, was einer kennt, ohne ihn kommt es, und niemand erfährt, wer es kennt.
#[tokio::test]
async fn nur_ungesehenes_laesst_sich_abschalten() {
    let (_, app) = app("rounds-ungesehen").await;
    let group = group(&app, &["bob"], &[]).await;
    call(&app, "bob", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 950, "watched_on": "2026-01-02" }))).await;
    let mut old = None;
    for (unseen, found) in [(true, 1), (false, 2)] {
        let id = start(&app, json!({ "kind": "film", "group_id": group, "replaces": old })).await;
        old = Some(id);
        assert_eq!(round(&app, "alice", id).await["unseen"], true, "anfangs gesetzt");
        assert_eq!(put(&app, "alice", id, "genres", json!({ "genres": [], "unseen": unseen })).await, 204);
        assert_eq!(put(&app, "bob", id, "genres", json!({ "genres": [], "unseen": !unseen })).await, 204, "das bestimmt Alice");
        let alice = round(&app, "alice", id).await;
        assert_eq!((&alice["unseen"], films(&alice).len()), (&json!(unseen), found));
        if !unseen {
            assert!(films(&alice).contains(&950));
            let keys = |film: &Value| film.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
            assert_eq!(keys(&alice["films"][0]), keys(&alice["films"][1]), "kein Hinweis am gesehenen Film");
        }
    }
}

#[tokio::test]
async fn laeuft_nichts_bleibt_die_auswahl_offen_und_kaufen_hilft() {
    let (_, app) = app("rounds-leer").await;
    has(&app, "alice", json!([337])).await;
    let id = start(&app, json!({ "kind": "film" })).await;
    assert_eq!(genres(&app, "alice", id, json!([80])).await, 400);
    let open = round(&app, "alice", id).await;
    assert_eq!((&open["drawn"], &open["mine"], &open["alone"]), (&json!(false), &json!([80]), &json!(true)));
    assert_eq!(put(&app, "alice", id, "genres", json!({ "genres": [80], "buy": true })).await, 204);
    let bought = round(&app, "alice", id).await;
    assert_eq!((films(&bought), &bought["films"][0]["places"]), (vec![949], &json!([])));
    assert_eq!(bought["films"][0]["shops"], json!(["Apple TV", "MagentaTV", "Sky Store"]));
}

#[tokio::test]
async fn entscheidungen_gelten_spaeter_aber_nicht_allein() {
    let (_, app) = app("rounds-gemerkt").await;
    let group = group(&app, &["bob"], &[]).await;
    let mut old = None;
    let mut again = async |film: i64, yes: bool| {
        let id = start(&app, json!({ "kind": "film", "group_id": group, "replaces": old })).await;
        old = Some(id);
        genres(&app, "alice", id, json!([])).await;
        genres(&app, "bob", id, json!([])).await;
        let found = films(&round(&app, "alice", id).await);
        vote(&app, "bob", id, film, json!(yes)).await;
        found
    };
    assert_eq!(again(950, false).await.len(), 2);
    // Bobs Nein hält „Bald“ auch bei Alice heraus, sein Ja schiebt „Heat“ nicht weg.
    assert_eq!(again(949, true).await, [949]);
    assert_eq!(again(949, true).await, [949]);
    let (_, saved) = call(&app, "bob", "GET", "/api/decisions", None).await;
    assert_eq!(saved.as_array().unwrap().iter().map(|d| (d["tmdb_id"].as_i64().unwrap(), d["yes"] == true)).collect::<std::collections::BTreeMap<_, _>>(), [(949, true), (950, false)].into());
    // Zurückgenommen ist „Bald“ wieder dabei.
    assert_eq!(call(&app, "bob", "DELETE", "/api/decisions/film/950", None).await.0, 204);
    assert_eq!(again(950, false).await.len(), 2);
    assert_eq!(call(&app, "bob", "PUT", "/api/decisions/film/950", Some(json!({ "yes": true }))).await.0, 204);
    assert_eq!(again(950, false).await.len(), 2);

    // Allein zählt die Stimmung: Das Nein gilt nicht, und es bleibt auch keines zurück.
    let (_, made) = call(&app, "bob", "POST", "/api/rounds", Some(json!({ "kind": "film" }))).await;
    let id = made["id"].as_i64().unwrap();
    genres(&app, "bob", id, json!([])).await;
    assert_eq!(films(&round(&app, "bob", id).await).len(), 2);
    assert_eq!(vote(&app, "bob", id, 949, json!(false)).await, 204);
    let (_, saved) = call(&app, "bob", "GET", "/api/decisions", None).await;
    assert!(saved.as_array().unwrap().iter().any(|d| d["tmdb_id"] == 949 && d["yes"] == true));
    // Allein beginnt man immer neu, auch mit Serien.
    let (_, shows) = call(&app, "bob", "POST", "/api/rounds", Some(json!({ "kind": "serie" }))).await;
    let shows = shows["id"].as_i64().unwrap();
    assert_ne!(shows, id);
    assert_eq!(genres(&app, "bob", shows, json!([27])).await, 400, "Horror gibt es bei Serien nicht");
    assert_eq!(genres(&app, "bob", shows, json!([80])).await, 204);
    let found = round(&app, "bob", shows).await;
    assert_eq!((&found["films"][0]["title"], &found["films"][0]["kind"]), (&json!("Breaking Bad"), &json!("serie")));
}

/// „Bis zum Match“: Schluss ist für alle, sobald alle zu demselben Film Ja sagen, und auf Wunsch geht es weiter.
#[tokio::test]
async fn bis_zum_match() {
    let (_, app) = app("rounds-match").await;
    let group = group(&app, &["bob", "carl"], &[]).await;
    let id = start(&app, json!({ "kind": "film", "group_id": group })).await;
    assert_eq!(put(&app, "alice", id, "genres", json!({ "genres": [], "until_match": true })).await, 204);
    assert_eq!(put(&app, "bob", id, "genres", json!({ "genres": [], "until_match": false })).await, 204, "das bestimmt Alice");
    let draw = async |user: &str| call(&app, user, "POST", &format!("/api/rounds/{id}/draw"), None).await.0;
    assert_eq!(draw("carl").await, 400, "erst Genres wählen");
    genres(&app, "carl", id, json!([])).await;
    let all = films(&round(&app, "alice", id).await);
    assert_eq!((all.len(), &round(&app, "bob", id).await["until_match"]), (2, &json!(true)));
    // Gibt es nichts Neues mehr, kommt nichts doppelt und nichts geht verloren.
    assert_eq!(draw("alice").await, 204);
    assert_eq!(films(&round(&app, "alice", id).await), all);

    // Zwei von dreien reichen nicht, und ein Nein verhindert das Match.
    for (user, film, yes) in [("alice", 949, true), ("bob", 949, true), ("alice", 950, true), ("bob", 950, true), ("carl", 949, false)] {
        assert_eq!(vote(&app, user, id, film, json!(yes)).await, 204);
        assert_eq!(round(&app, "alice", id).await["match_id"], json!(null), "{user} {film}");
    }
    assert_eq!(call(&app, "carl", "GET", "/api/news", None).await.1["rounds"][0]["id"], id);
    // Hört Carl auf, zählt nur, was er schon abgelehnt hat.
    assert_eq!(put(&app, "carl", id, "stop", json!({ "stopped": true })).await, 204);
    let bob = round(&app, "bob", id).await;
    assert_eq!((&bob["match_id"], bob["people"].as_array().unwrap().iter().all(|p| p["done"] == true)), (&json!(950), true));
    // Eine Stimme, die zu spät kommt, ändert nichts.
    assert_eq!(vote(&app, "bob", id, 950, json!(null)).await, 204);
    assert_eq!(round(&app, "bob", id).await["films"].as_array().unwrap().iter().find(|f| f["tmdb_id"] == 950).unwrap()["vote"], true);

    // Carl sucht für alle weiter. „Bald“ bleibt als früherer Fund stehen und beendet die Suche nicht noch einmal.
    assert_eq!(put(&app, "carl", id, "stop", json!({ "stopped": false })).await, 204);
    vote(&app, "carl", id, 950, json!(true)).await;
    let alice = round(&app, "alice", id).await;
    assert_eq!((&alice["match_id"], alice["films"].as_array().unwrap().iter().filter(|f| f["matched_before"] == true).count()), (&json!(null), 1));
    vote(&app, "carl", id, 949, json!(true)).await;
    assert_eq!(round(&app, "alice", id).await["match_id"], 949);

    // Allein gibt es kein Match, und ohne die Option beendet ein gemeinsames Ja nichts.
    let alone = start(&app, json!({ "kind": "film" })).await;
    assert_eq!(put(&app, "alice", alone, "genres", json!({ "genres": [], "until_match": true })).await, 204);
    assert_eq!(round(&app, "alice", alone).await["until_match"], false);
}

/// Der Gast kommt nur mit dem Link herein, sieht nichts Persönliches, und nach dem Ende ist Schluss.
#[tokio::test]
async fn gast_mit_link() {
    let (movies, app) = app("rounds-gast").await;
    has(&app, "alice", json!([8])).await;
    call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 949 }))).await;
    let id = start(&app, json!({ "kind": "film", "guest": true })).await;
    assert_eq!(call(&app, "alice", "GET", "/api/rounds/guest", None).await.1, id);
    let mine = round(&app, "alice", id).await;
    let link = mine["link"].as_str().unwrap().to_string();
    assert!(link.len() > 64 && link.starts_with("/ext/film/"));
    let stored: (String, String) = sqlx::query_as("SELECT hash, sealed FROM rounds WHERE id = ?").bind(id).fetch_one(&movies.kit.db).await.unwrap();
    let token = link.rsplit('/').next().unwrap();
    assert!(stored.0 != token && !stored.1.contains(token));

    let guest = async |method: &str, what: &str, body: Option<Value>| call_ext(&app, None, method, &format!("{link}{what}"), body).await;
    assert_eq!(call_ext(&app, None, "GET", "/ext/film/falsch/stand", None).await.0, 404);
    assert_eq!(call_ext(&app, None, "GET", "/ext/film/falsch", None).await.0, 404);
    assert_eq!(call_ext(&app, None, "GET", "/ext/film-dateien/app.js", None).await.0, 404);
    for name in ["round-ui.js", "round-guest.js", "swipe.js", "app.css"] {
        assert_eq!(call_ext(&app, None, "GET", &format!("/ext/film-dateien/{name}"), None).await.0, 200);
    }
    let (_, first) = guest("GET", "/stand", None).await;
    assert_eq!((&first["started_by"], &first["starter"], &first["link"]), (&json!("alice"), &json!(false), &json!(null)));
    assert_eq!(first["people"], json!([{ "name": "Gast", "me": true, "picked": false, "done": false }, { "name": "alice", "me": false, "picked": false, "done": false }]));
    // Anzahl und Kaufen bestimmt Alice.
    assert_eq!(guest("PUT", "/genres", Some(json!({ "genres": [18], "buy": true, "size": 50 }))).await.0, 204);
    assert_eq!(genres(&app, "alice", id, json!([80])).await, 204);
    let (_, drawn) = guest("GET", "/stand", None).await;
    assert_eq!((films(&drawn), &drawn["buy"], &drawn["size"]), (vec![949, 950], &json!(false), &json!(10)));
    // Was Alice vorgemerkt hat, verrät die Seite nicht.
    assert_eq!((&drawn["films"][0]["listed"], &round(&app, "alice", id).await["films"][0]["listed"]), (&json!(false), &json!(true)));

    for film in [949, 950] {
        assert_eq!(guest("PUT", "/vote", Some(json!({ "tmdb_id": film, "yes": true }))).await.0, 204);
    }
    vote(&app, "alice", id, 949, json!(true)).await;
    assert_eq!(put(&app, "alice", id, "stop", json!({ "stopped": true })).await, 204);
    assert_eq!(guest("GET", "/stand", None).await.1["films"][0]["yes"], 2);
    let saved: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM decisions").fetch_one(&movies.kit.db).await.unwrap();
    assert_eq!(saved, 1, "nur die von Alice");

    // Eine neue Runde behält den Link, das Ende macht ihn ungültig.
    let next = start(&app, json!({ "kind": "film", "guest": true, "replaces": id })).await;
    assert_eq!(guest("GET", "/stand", None).await.1["id"], next);
    assert_eq!(call(&app, "alice", "DELETE", &format!("/api/rounds/{next}"), None).await.0, 204);
    assert_eq!((guest("GET", "/stand", None).await.0, guest("PUT", "/genres", Some(json!({ "genres": [] }))).await.0), (404, 404));
    let fresh = start(&app, json!({ "kind": "film", "guest": true })).await;
    assert_ne!(round(&app, "alice", fresh).await["link"], link.as_str());
    assert_eq!(guest("GET", "/stand", None).await.0, 404);
    let path = round(&app, "alice", fresh).await["link"].as_str().unwrap().to_string();
    sqlx::query("UPDATE rounds SET expires_at = '2026-01-01T00:00:00Z'").execute(&movies.kit.db).await.unwrap();
    assert_eq!(call_ext(&app, None, "GET", &format!("{path}/stand"), None).await.0, 404);
}

#[test]
fn watchlist_zuerst_und_jeder_wunsch_kommt_vor() {
    let film = |tmdb_id, genres: &[i64], source| Candidate { tmdb_id, genres: genres.into(), source };
    let mut pool: Vec<Candidate> = (0..20).map(|id| film(id, &[35], Source::Tmdb)).collect();
    pool.extend((20..30).map(|id| film(id, &[27], Source::Tmdb)));
    pool.push(film(99, &[27, 35], Source::Tmdb));
    let wishes = [vec![35], vec![27]];
    let horror = |picked: &[Candidate]| picked.iter().filter(|f| f.genres.contains(&27)).count();
    let picked = pick(pool.clone(), &wishes, 10);
    assert!(picked.len() == 10 && picked.iter().any(|f| f.tmdb_id == 99) && (5..=6).contains(&horror(&picked)), "{picked:?}");

    // Eine lange Watchlist voller Komödien verdrängt den Horror nicht, steht aber vorn.
    pool.extend((100..140).map(|id| film(id, &[35], Source::Watchlist)));
    pool.push(film(200, &[35, 27], Source::Watchlist));
    pool.push(film(300, &[27], Source::Yes));
    let picked = pick(pool, &wishes, 10);
    assert_eq!(picked[0].tmdb_id, 200);
    assert!(picked.is_sorted_by_key(|f| f.source) && horror(&picked) >= 4 && picked.iter().any(|f| f.tmdb_id == 300), "{picked:?}");
    // Gibt es zu wenig, endet es trotzdem.
    assert_eq!(pick(vec![film(1, &[35], Source::Tmdb), film(2, &[18], Source::Tmdb)], &wishes, 10).len(), 1);
}

/// „Schon gesehen“ trägt ohne Datum ein, zählt für die anderen als Nein und lässt sich mit „Einen zurück“ ganz zurücknehmen.
#[tokio::test]
async fn schon_gesehen_kommt_ins_eigene_tagebuch() {
    let (_, app) = app("rounds-gesehen").await;
    let group = group(&app, &["bob"], &[]).await;
    call(&app, "bob", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 949 }))).await;
    let id = start(&app, json!({ "kind": "film", "group_id": group })).await;
    genres(&app, "alice", id, json!([])).await;
    genres(&app, "bob", id, json!([])).await;
    let seen = async || put(&app, "bob", id, "vote", json!({ "tmdb_id": 949, "yes": false, "seen": true })).await;
    let get = async |user: &str, path: &str| call(&app, user, "GET", path, None).await.1;
    let days = async |user: &str| get(user, "/api/diary").await.as_array().unwrap().iter().map(|e| e["watched_on"].clone()).collect::<Vec<_>>();

    assert_eq!(seen().await, 204);
    assert_eq!((days("bob").await, days("alice").await), (vec![json!("")], vec![]));
    assert_eq!(get("bob", "/api/watchlist").await, json!([]));
    assert_eq!(get("bob", "/api/decisions").await, json!([]));
    // `unseen` ist nur die Einstellung der Runde, bei Personen und Filmen darf nichts davon stehen.
    let alice = round(&app, "alice", id).await;
    assert!(!format!("{}{}", alice["people"], alice["films"]).contains("seen"));
    // Zweimal tippen trägt nicht zweimal ein.
    assert_eq!(seen().await, 204);
    assert_eq!(days("bob").await.len(), 1);

    assert_eq!(vote(&app, "bob", id, 949, json!(null)).await, 204);
    assert_eq!(days("bob").await.len(), 0);
    assert_eq!(get("bob", "/api/watchlist").await[0]["tmdb_id"], 949);

    // Was schon im Tagebuch steht, bekommt keinen zweiten Eintrag, und „Einen zurück“ lässt es stehen.
    call(&app, "bob", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2024" }))).await;
    assert_eq!(seen().await, 204);
    assert_eq!(vote(&app, "bob", id, 949, json!(null)).await, 204);
    assert_eq!(days("bob").await, [json!("2024")]);
}
