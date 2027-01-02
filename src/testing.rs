//! Hilfen für Tests: nachgebautes TMDB mit Antworten in der Form der echten API.

use std::{collections::HashMap, sync::Mutex};

use axum::{
    extract::{Path, Query},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use bauhaus_kit::testing::config;
use serde_json::{json, Value};

use crate::{iptv::Xtream, jellyfin::Accounts, jellyseerr::Jellyseerr, letterboxd::Letterboxd, ntfy::Ntfy, omdb::Omdb, tmdb::{Kind, Tmdb}, Movies, Services};

/// Dort antwortet niemand, wie bei einem Ausfall.
pub const UNREACHABLE: &str = "http://127.0.0.1:1";

/// Ein blaues PNG aus sechs Punkten, steht für jedes Plakat in klein.
const BLUE: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x02\x00\x00\x00\x03\x08\x02\x00\x00\x00\x36\x88\x49\xd6\x00\x00\x00\x10\x49\x44\x41\x54\x78\x9c\x63\x10\xb1\x59\x00\x44\x0c\x28\x14\x00\x37\xdd\x05\xa1\xc5\x98\x4b\x54\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

fn heat() -> Value {
    json!({ "adult": false, "id": 949, "title": "Heat", "original_title": "Heat", "original_language": "en",
        "overview": "", "release_date": "1995-12-15", "poster_path": "/heat.jpg", "vote_average": 7.9, "vote_count": 7000, "genre_ids": [80, 18] })
}

fn breaking_bad() -> Value {
    json!({ "id": 1396, "name": "Breaking Bad", "original_name": "Breaking Bad", "first_air_date": "2008-01-20", "poster_path": "/bb.jpg",
        "vote_average": 8.9, "vote_count": 15000, "backdrop_path": "/bb-szene.jpg", "overview": " Ein Lehrer wird kriminell. " })
}

/// Specials, dann Staffel 1 bis 3 alt, 4 und 5 neuer, 6 angekündigt.
fn seasons() -> Value {
    let days = [Some("2009-02-17"), Some("2008-01-20"), Some("2009-03-08"), Some("2010-03-21"), Some("2021-07-17"), Some("2022-07-15"), Some("2999-01-01")];
    days.iter().enumerate().map(|(i, day)| json!({ "season_number": i, "air_date": day, "episode_count": if i == 1 { 3 } else { 10 }, "name": "" })).collect()
}

fn with(mut value: Value, extra: Value) -> Value {
    value.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    value
}

fn allowed(headers: &HeaderMap, query: &HashMap<String, String>) -> bool {
    let token = headers.get("authorization").is_some_and(|v| v == "Bearer lang.mit.punkten");
    token || query.get("api_key").is_some_and(|k| k == "kurz")
}

fn credits() -> Value {
    json!({ "cast": [{ "id": 1158, "name": "Al Pacino", "profile_path": "/pacino.jpg", "character": "Vincent Hanna", "order": 0 }, { "id": 380, "name": "Robert De Niro", "character": "Neil McCauley", "order": 1 }],
        "crew": [{ "id": 638, "name": "Michael Mann", "job": "Director" }, { "id": 638, "name": "Michael Mann", "job": "Producer" }] })
}

async fn person(Path(id): Path<i64>) -> (StatusCode, Json<Value>) {
    if id == 1158 { (StatusCode::OK, Json(json!({ "id": id, "name": "Al Pacino", "profile_path": "/pacino.jpg" }))) } else { (StatusCode::NOT_FOUND, Json(json!({}))) }
}

/// „Heat“ zweimal, dazu Produktion, Erotik und eine unbrauchbare Zeile.
async fn movie_credits() -> Json<Value> {
    let film = |id: i64, votes: i64, extra: Value| with(json!({ "id": id, "title": format!("Film {id}"), "release_date": "", "vote_count": votes, "adult": false }), extra);
    Json(json!({ "id": 1158, "cast": [film(12, 3, json!({})), film(949, 7000, json!({ "character": "Vincent Hanna" })), film(13, 9, json!({ "adult": true })), { "id": 14, "title": null }],
        "crew": [film(949, 7000, json!({ "job": "Director" })), film(950, 50, json!({ "job": "Director" })), film(15, 99, json!({ "job": "Producer" }))] }))
}

async fn title(Path((kind, id)): Path<(String, i64)>, Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    if !allowed(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "status_code": 7, "success": false })));
    }
    match (kind.as_str(), id) {
        ("movie", 949) => (StatusCode::OK, Json(with(heat(), json!({ "runtime": 170, "external_ids": { "imdb_id": "tt0113277" },
            "genres": [{ "name": "Krimi" }], "origin_country": ["US"], "credits": credits(), "belongs_to_collection": { "id": 10, "name": "Heat Filmreihe" } })))),
        ("movie", 950) => (StatusCode::OK, Json(json!({ "id": 950, "title": "Bald", "original_title": "Soon", "genres": [{ "name": "Drama" }], "origin_country": ["DE"], "credits": credits(), "release_date": "2998-01-01", "release_dates": { "results": [
            { "iso_3166_1": "DE", "release_dates": [{ "release_date": "2998-06-01T00:00:00.000Z", "type": 4 }, { "release_date": "2998-03-01T00:00:00.000Z", "type": 3 }] }] } }))),
        ("tv", 1396) => (StatusCode::OK, Json(with(breaking_bad(), json!({ "number_of_seasons": 5, "episode_run_time": [], "genres": [{ "id": 18, "name": "Drama" }, { "id": 80, "name": "Krimi" }],
            "videos": { "results": [{ "key": "abc-DE_1", "site": "YouTube", "type": "Trailer", "iso_639_1": "de", "official": true }] }, "last_episode_to_air": { "runtime": 47 }, "next_episode_to_air": { "season_number": 6 }, "origin_country": ["US"],
            "created_by": [{ "id": 66633, "name": "Vince Gilligan" }], "aggregate_credits": { "cast": [{ "id": 17419, "name": "Bryan Cranston", "order": 0, "roles": [{ "character": "Walter White" }] }] }, "seasons": seasons(), "external_ids": { "imdb_id": "tt0903747" } })))),
        ("movie", 951) => (StatusCode::OK, Json(json!({ "id": 951, "title": "Heat 2", "release_date": "2021-05-01", "belongs_to_collection": { "id": 10 } }))),
        ("collection", 10) => (StatusCode::OK, Json(json!({ "id": 10, "name": "Heat Filmreihe", "parts": [
            { "id": 952, "title": "Heat 3", "release_date": "2999-01-01" }, { "id": 951, "title": "Heat 2", "release_date": "2021-05-01", "poster_path": "/heat-2.jpg" },
            heat(), { "id": 953, "title": "Heat 4", "release_date": "" }] }))),
        ("movie", 238) => (StatusCode::OK, Json(json!({ "id": 238, "title": "Der Pate (neu)", "release_date": "1972-03-14", "poster_path": "/pate.jpg" }))),
        _ => (StatusCode::NOT_FOUND, Json(json!({ "status_code": 34, "success": false }))),
    }
}

/// Zum Entdecken gibt es nur zwei Filme, auf jeder Seite dieselben.
async fn two_films() -> Json<Value> {
    Json(json!({ "page": 1, "total_pages": 3, "results": [heat(), { "id": 950, "title": "Bald", "release_date": "2998-01-01", "genre_ids": [18] }] }))
}

/// Nach Jahren und Genres gefiltert nur das, was hineinpasst. Bei Diensten läuft nur etwas auf Netflix.
async fn discover(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    let Json(mut found) = two_films().await;
    let limit = |key: &str, open: &str| query.get(key).cloned().unwrap_or(open.into());
    let (from, to) = (limit("primary_release_date.gte", "0"), limit("primary_release_date.lte", "9"));
    found["results"].as_array_mut().unwrap().retain(|f| (from.as_str()..=to.as_str()).contains(&f["release_date"].as_str().unwrap()));
    if let Some(genres) = query.get("with_genres").filter(|_| query.contains_key("without_genres")) {
        found["results"].as_array_mut().unwrap().retain(|f| f["genre_ids"].as_array().unwrap().iter().any(|id| genres.split('|').any(|g| g == id.to_string())));
    }
    if query.get("with_watch_providers").is_some_and(|ids| ids.split('|').all(|id| id != "8")) {
        found["results"] = json!([]);
    }
    Json(found)
}

/// Deutsche Titel, wie die Suche sie holt. Bei „Obsession“ ist eine Zeile unbrauchbar.
fn search(kind: Kind, query: &HashMap<String, String>, headers: &HeaderMap) -> (StatusCode, Json<Value>) {
    if !allowed(headers, query) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "status_code": 7, "success": false })));
    }
    let film = |id: i64, title: &str, original: &str, date: &str, popularity: f64| {
        json!({ "id": id, "title": title, "original_title": original, "release_date": date, "poster_path": null, "popularity": popularity })
    };
    let (total_pages, results) = match (kind, query["query"].as_str(), query.get("year").map(String::as_str)) {
        (Kind::Film, "heat", _) => (2, vec![heat(), film(1, "Heat 3", "Heat 3", "", 5.0)]),
        (Kind::Serie, "heat", _) => (1, vec![breaking_bad()]),
        (Kind::Film, "obsession", None) => (1, vec![
            json!({ "id": 9, "title": null, "name": "Obsession" }),
            film(2, "Secret Obsession", "Secret Obsession", "2019-07-18", 90.0),
            film(3, "Obsession", "Obsession", "1976-08-01", 4.0),
            film(4, "Obsession – Du sollst mich lieben", "Obsession", "2026-05-15", 80.0),
        ]),
        (Kind::Film, "obsession", Some("2026")) => (1, vec![film(4, "Obsession – Du sollst mich lieben", "Obsession", "2026-05-15", 80.0)]),
        (Kind::Serie, "obsession", _) if !query.contains_key("first_air_date_year") => (1, vec![with(breaking_bad(), json!({ "id": 5, "name": "Obsession", "original_name": "Obsession", "popularity": 20.0 }))]),
        _ => (0, vec![]),
    };
    let page: u32 = query["page"].parse().unwrap();
    (StatusCode::OK, Json(json!({ "page": page, "total_pages": total_pages, "results": results })))
}

async fn find(Path(id): Path<String>) -> Json<Value> {
    Json(match id.as_str() {
        "tt0113277" => json!({ "movie_results": [heat()], "tv_results": [] }),
        "tt0903747" => json!({ "movie_results": [], "tv_results": [breaking_bad()] }),
        _ => json!({ "movie_results": [], "tv_results": [] }),
    })
}

fn service_id(name: &str) -> i64 {
    match name { "Netflix" => 8, "Netflix with Ads" => 1796, "WOW with Ads" => 30, "Apple TV" => 2, "ARD Mediathek" => 219, "Joyn" => 304, "MagentaTV" => 178, "Sky Store" => 130, _ => 15 }
}

/// Alle Dienste, bei Filmen und Serien verschieden. „Apple TV“ ist nur ein Laden.
async fn services(Path(kind): Path<String>) -> Json<Value> {
    let service = |name: &str, priority: i64| json!({ "provider_id": service_id(name), "provider_name": name, "logo_path": "/l.jpg", "display_priority": 99, "display_priorities": { "DE": priority } });
    let films = vec![service("Apple TV", 0), service("WOW with Ads", 3), service("Netflix", 1)];
    Json(json!({ "results": if kind == "movie" { films } else { vec![service("Netflix with Ads", 2), service("Netflix", 1)] } }))
}

async fn providers(Path((kind, _)): Path<(String, i64)>) -> Json<Value> {
    let offer = |name: &str, logo: &str| json!({ "provider_id": service_id(name), "provider_name": name, "logo_path": logo, "display_priority": 1 });
    let us = json!({ "link": "https://www.themoviedb.org/x", "flatrate": [offer("Hulu", "/h.jpg")] });
    let de = json!({ "link": "https://www.themoviedb.org/movie/949/watch?locale=DE",
        "flatrate": [offer("Netflix with Ads", "/w.jpg"), offer("Netflix", "/n.jpg"), offer("WOW with Ads", "//boese.example/x.jpg")],
        "free": [offer("ARD Mediathek", "/ard.jpg")], "ads": [offer("Joyn", "/j.jpg"), offer("ARD Mediathek", "/ard.jpg")],
        "rent": [offer("Apple TV", "/a.jpg"), offer("MagentaTV", "/m.jpg")], "buy": [offer("Apple TV", "/a.jpg"), offer("Sky Store", "/s.jpg")] });
    Json(if kind == "movie" { json!({ "id": 1, "results": { "US": us, "DE": de } }) } else { json!({ "id": 1, "results": { "US": us } }) })
}

/// Englische Titel, wie der Import sie sucht. „Twin“ gibt es zweimal.
async fn search_films(Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    if query["language"] == "de-DE" {
        return search(Kind::Film, &query, &headers);
    }
    let film = |id: i64, title: &str, date: &str| json!({ "id": id, "title": title, "release_date": date, "vote_count": 100 });
    let results = match query["query"].as_str() {
        "Heat" => vec![heat()],
        "Twin" => vec![film(949, "Twin", "2000-01-01"), film(950, "Twin", "2000-05-01")],
        _ => vec![],
    };
    (StatusCode::OK, Json(json!({ "page": 1, "total_pages": 1, "results": results })))
}

/// Serien, wie der Import sie sucht. „Twin“ heißt auch eine Serie.
async fn search_shows(Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    if query["language"] == "de-DE" {
        return search(Kind::Serie, &query, &headers);
    }
    let results = match query["query"].as_str() {
        "Breaking Bad" => vec![breaking_bad()],
        "Twin" => vec![with(breaking_bad(), json!({ "name": "Twin", "original_name": "Twin", "first_air_date": "2000-03-01" }))],
        _ => vec![],
    };
    (StatusCode::OK, Json(json!({ "page": 1, "total_pages": 1, "results": results })))
}

/// ZIP-Datei wie der Export von Letterboxd.
pub fn zip_file(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, content) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Verbindet einen Nutzer mit seinem Konto beim nachgebauten Jellyfin.
pub async fn jellyfin_login(app: &Router, user: &str, name: &str) {
    let (status, _) = bauhaus_kit::testing::call(app, user, "POST", "/api/jellyfin", Some(json!({ "username": name, "password": "geheim" }))).await;
    assert_eq!(status, 200);
}

/// Jellyfin mit den Konten Alice, Bob und Abgelaufen, dessen Token gleich wieder ungültig ist. Nur Alice hat etwas gesehen.
/// Der Token ist „token-“ und die Nummer des Kontos, und er gilt nur für dessen Daten. Das Passwort ist immer „geheim“.
pub async fn fake_jellyfin() -> String {
    let login = |headers: HeaderMap, Json(input): Json<Value>| async move {
        let device = headers["authorization"].to_str().unwrap().contains("DeviceId=\"") && !headers["authorization"].to_str().unwrap().contains("Token=");
        let id = match input["Username"].as_str() { Some("Alice") => "a1", Some("Bob") => "b2", Some("Abgelaufen") => "c3", _ => "" };
        if !device || id.is_empty() || input["Pw"] != "geheim" {
            return (StatusCode::UNAUTHORIZED, Json(json!({})));
        }
        (StatusCode::OK, Json(json!({ "User": { "Id": id, "Name": input["Username"] }, "AccessToken": format!("token-{id}") })))
    };
    let items = |headers: HeaderMap, Query(query): Query<HashMap<String, String>>| async move {
        let token = headers["authorization"].to_str().unwrap().ends_with(&format!("Token=\"token-{}\"", query["userId"]));
        if !token || query["userId"] == "c3" {
            return (StatusCode::UNAUTHORIZED, Json(json!({})));
        }
        let played = |at: &str| json!({ "Played": true, "PlayCount": 1, "LastPlayedDate": at });
        let episode = |season: i64, number: i64, at: &str| {
            json!({ "Id": format!("{season}-{number}"), "SeriesId": "s1", "ParentIndexNumber": season, "IndexNumber": number, "UserData": played(at) })
        };
        let items = match (query["userId"].as_str(), query["includeItemTypes"].as_str()) {
            ("b2", "Movie") if !query.contains_key("isPlayed") => json!([{ "Id": "m9", "ProviderIds": { "Tmdb": "950" } }]),
            // Zwei Fassungen desselben Films zählen einmal. Ohne Nummer von TMDB geht es nicht.
            ("a1", "Movie") => json!([
                { "Id": "m1", "ProviderIds": { "Tmdb": "949", "Imdb": "tt0113277" }, "UserData": played("2026-03-07T12:30:00.1234567Z") },
                { "Id": "m2", "ProviderIds": { "Tmdb": "949" }, "UserData": played("2026-03-01T12:30:00Z") },
                { "Id": "m3", "ProviderIds": {}, "UserData": played("2026-03-08T12:30:00Z") },
            ]),
            ("a1", "Episode") => json!([
                episode(1, 1, "2026-02-08T12:00:00Z"), episode(1, 2, "2026-02-10T12:00:00Z"), episode(1, 3, "2026-02-09T12:00:00Z"),
                episode(2, 1, "2026-02-11T12:00:00Z"),
            ]),
            ("a1", "Series") => json!([{ "Id": "s1", "ProviderIds": { "Tmdb": "1396" }, "UserData": { "Played": false } }]),
            _ => json!([]),
        };
        (StatusCode::OK, Json(json!({ "Items": items, "TotalRecordCount": 0, "StartIndex": 0 })))
    };
    serve(Router::new().route("/Users/AuthenticateByName", post(login)).route("/Sessions/Logout", post(|| async { StatusCode::NO_CONTENT })).route("/Items", get(items))).await
}

pub async fn serve(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    base
}

pub async fn fake_tmdb() -> String {
    let router = Router::new().route("/{kind}/{id}", get(title)).route("/person/{id}", get(person)).route("/person/{id}/movie_credits", get(movie_credits)).route("/search/movie", get(search_films))
        .route("/search/tv", get(search_shows)).route("/movie/top_rated", get(two_films)).route("/discover/movie", get(discover))
        .route("/discover/tv", get(|| async { Json(json!({ "page": 1, "total_pages": 1, "results": [with(breaking_bad(), json!({ "genre_ids": [18, 80] }))] })) }))
        .route("/find/{id}", get(find))
        .route("/{kind}/{id}/watch/providers", get(providers))
        .route("/watch/providers/{kind}", get(services))
        .route("/{kind}/{id}/images", get(|| async { Json(json!({ "posters": [{ "file_path": "/heat.jpg" }, { "file_path": "/heat-2.jpg" }, { "file_path": "/x.svg" }] })) }))
        // Statt eines Bildes die Adresse, damit der Test sieht, was geholt wurde.
        .route("/t/p/w92/{file}", get(|| async { BLUE }))
        .route("/t/p/{size}/{file}", get(|uri: axum::http::Uri| async move { Json(uri.path().to_string()) }));
    serve(router).await
}

pub async fn app(name: &'static str) -> (Movies, Router) {
    app_with(name, fake_tmdb().await).await
}

pub async fn app_with(name: &'static str, tmdb: String) -> (Movies, Router) {
    build(name, tmdb, Some(Omdb::new(fake_omdb().await, "test".into()).unwrap()), None).await
}

pub async fn app_with_iptv(name: &'static str, base: &str, password: &str) -> (Movies, Router) {
    build(name, fake_tmdb().await, None, Some(Xtream::new(base, "moritz".into(), password.into()).unwrap())).await
}

pub async fn app_with_omdb(name: &'static str, omdb: Option<Omdb>) -> (Movies, Router) {
    build(name, fake_tmdb().await, omdb, None).await
}

async fn build(name: &'static str, tmdb: String, omdb: Option<Omdb>, iptv: Option<Xtream>) -> (Movies, Router) {
    let tmdb = Tmdb::new(tmdb.clone(), tmdb, Some("kurz".into())).unwrap();
    let jellyfin = Accounts::test(&fake_jellyfin().await);
    let services = Services {
        tmdb,
        jellyseerr: Some(Jellyseerr::new("https://anfragen.example")),
        jellyfin: Some(jellyfin),
        letterboxd: Letterboxd::new(UNREACHABLE.into()).unwrap(),
        omdb,
        ntfy: Some(Ntfy::new(fake_ntfy().await, Some("richtig".into()), None).unwrap()),
        iptv,
    };
    crate::build(config(name), services).await.unwrap()
}

/// Xtream mit wenigen Titeln, geschrieben, wie Anbieter es tun: Zahlen als Text, Kürzel im Namen, Lücken.
pub async fn fake_xtream() -> String {
    let answer = |Query(query): Query<HashMap<String, String>>| async move {
        let films = json!([
            { "num": 1, "name": "DE - Heat (1995) 4K", "stream_type": "movie", "stream_id": 1, "rating": 7.9, "category_id": "10" },
            { "num": "2", "name": "The Matrix", "stream_id": 2, "tmdb": "603", "year": "1999", "rating": null },
            { "num": 3, "name": "|DE| Das Leben der Anderen HD", "stream_id": 3, "tmdb": "", "year": null },
            { "num": 4, "name": "Die fabelhafte Welt der Amelie", "title": null, "stream_id": 4, "tmdb": 0, "release_date": "2001-08-16" },
            { "num": 5, "name": null },
        ]);
        let shows = json!([
            { "name": "Breaking Bad", "series_id": 1, "releaseDate": "2013-08-11", "release_date": "2013-08-11", "backdrop_path": [] },
            { "name": "Dark [DE]", "series_id": 2, "tmdb": 70523 },
        ]);
        let body = match (query["username"].as_str(), query["password"].as_str(), query["action"].as_str()) {
            ("moritz", "geheim", "get_vod_streams") => films.to_string(),
            ("moritz", "geheim", "get_series") => shows.to_string(),
            ("moritz", "kaputt", _) => "[{\"name\": \"Hea".into(),
            ("moritz", "leer", _) => "[]".into(),
            _ => json!({ "user_info": { "auth": 0 } }).to_string(),
        };
        ([("content-type", "application/json")], body)
    };
    serve(Router::new().route("/player_api.php", get(answer))).await
}

static MESSAGES: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);

/// Holt die Nachrichten an ein Thema ab, als „Titel|Text“. Alle Tests teilen sich die Liste, also braucht jeder ein eigenes Thema.
pub fn take_messages(topic: &str) -> Vec<String> {
    MESSAGES.lock().unwrap().extract_if(.., |(t, _)| t == topic).map(|(_, text)| text).collect()
}

async fn fake_ntfy() -> String {
    let publish = |headers: HeaderMap, Json(body): Json<Value>| async move {
        let text = |key: &str| body[key].as_str().unwrap().to_string();
        if headers["authorization"] != "Bearer richtig" || text("topic") == "verboten" {
            return StatusCode::FORBIDDEN;
        }
        MESSAGES.lock().unwrap().push((text("topic"), format!("{}|{}", text("title"), text("message"))));
        StatusCode::OK
    };
    serve(Router::new().route("/", post(publish))).await
}

/// OMDb kennt „Heat“ und „Breaking Bad“. Mit dem Schlüssel „limit“ ist das Tageslimit erreicht.
pub async fn fake_omdb() -> String {
    let show = |Query(query): Query<HashMap<String, String>>| async move {
        let error = |text: &str| (StatusCode::UNAUTHORIZED, Json(json!({ "Response": "False", "Error": text })));
        match (query["apikey"].as_str(), query["i"].as_str()) {
            ("limit", _) => error("Request limit reached!"),
            ("test", "tt0113277") => (StatusCode::OK, Json(json!({ "Title": "Heat", "imdbRating": "8.3", "imdbVotes": "800,000", "Response": "True",
                "Ratings": [{ "Source": "Internet Movie Database", "Value": "8.3/10" }, { "Source": "Rotten Tomatoes", "Value": "84%" }] }))),
            ("test", _) => (StatusCode::OK, Json(json!({ "Title": "Breaking Bad", "imdbRating": "9.5", "Response": "True", "Ratings": [] }))),
            _ => error("Invalid API key!"),
        }
    };
    serve(Router::new().route("/", get(show))).await
}
