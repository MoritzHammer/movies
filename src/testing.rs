//! Hilfen für Tests: nachgebautes TMDB mit Antworten in der Form der echten API.

use std::collections::HashMap;

use axum::{
    extract::{Path, Query},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use bauhaus_kit::testing::config;
use serde_json::{json, Value};

use crate::{jellyseerr::Jellyseerr, tmdb::Tmdb, Movies};

/// Dort antwortet niemand, wie bei einem Ausfall.
pub const UNREACHABLE: &str = "http://127.0.0.1:1";

fn heat() -> Value {
    json!({ "adult": false, "id": 949, "title": "Heat", "original_title": "Heat", "original_language": "en",
        "overview": "", "release_date": "1995-12-15", "poster_path": "/heat.jpg", "vote_average": 7.9, "vote_count": 7000 })
}

fn breaking_bad() -> Value {
    json!({ "id": 1396, "name": "Breaking Bad", "original_name": "Breaking Bad", "first_air_date": "2008-01-20", "poster_path": "/bb.jpg",
        "vote_average": 8.9, "vote_count": 15000 })
}

fn with(mut value: Value, extra: Value) -> Value {
    value.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    value
}

fn allowed(headers: &HeaderMap, query: &HashMap<String, String>) -> bool {
    let token = headers.get("authorization").is_some_and(|v| v == "Bearer lang.mit.punkten");
    token || query.get("api_key").is_some_and(|k| k == "kurz")
}

async fn title(Path((kind, id)): Path<(String, i64)>, Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    if !allowed(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "status_code": 7, "success": false })));
    }
    match (kind.as_str(), id) {
        ("movie", 949) => (StatusCode::OK, Json(with(heat(), json!({ "runtime": 170, "external_ids": { "imdb_id": "tt0113277" } })))),
        ("tv", 1396) => (StatusCode::OK, Json(with(breaking_bad(), json!({ "number_of_seasons": 5, "episode_run_time": [], "last_episode_to_air": { "runtime": 47 }, "external_ids": { "imdb_id": "tt0903747" } })))),
        _ => (StatusCode::NOT_FOUND, Json(json!({ "status_code": 34, "success": false }))),
    }
}

async fn search(Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    if !allowed(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "status_code": 7, "success": false })));
    }
    let undated = json!({ "id": 1, "media_type": "movie", "title": "Heat 3", "original_title": "Heat 3", "release_date": "", "poster_path": null });
    let person = json!({ "id": 2, "media_type": "person", "name": "Heather" });
    let results = [with(heat(), json!({ "media_type": "movie" })), undated, person, with(breaking_bad(), json!({ "media_type": "tv" }))];
    let page: u32 = query["page"].parse().unwrap();
    (StatusCode::OK, Json(json!({ "page": page, "total_pages": 2, "total_results": 4, "results": results })))
}

async fn find(Path(id): Path<String>) -> Json<Value> {
    Json(match id.as_str() {
        "tt0113277" => json!({ "movie_results": [heat()], "tv_results": [] }),
        "tt0903747" => json!({ "movie_results": [], "tv_results": [breaking_bad()] }),
        _ => json!({ "movie_results": [], "tv_results": [] }),
    })
}

async fn providers(Path((kind, _)): Path<(String, i64)>) -> Json<Value> {
    let offer = |name: &str, logo: &str| json!({ "provider_id": 1, "provider_name": name, "logo_path": logo, "display_priority": 1 });
    let us = json!({ "link": "https://www.themoviedb.org/x", "flatrate": [offer("Hulu", "/h.jpg")] });
    let de = json!({ "link": "https://www.themoviedb.org/movie/949/watch?locale=DE",
        "flatrate": [offer("Netflix with Ads", "/w.jpg"), offer("Netflix", "/n.jpg"), offer("WOW with Ads", "//boese.example/x.jpg")],
        "rent": [offer("Apple TV", "/a.jpg")], "buy": [offer("Apple TV", "/a.jpg")] });
    Json(if kind == "movie" { json!({ "id": 1, "results": { "US": us, "DE": de } }) } else { json!({ "id": 1, "results": { "US": us } }) })
}

/// Englische Titel, wie der Import sie sucht. „Twin“ gibt es zweimal.
async fn search_films(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    let film = |id: i64, title: &str, date: &str| json!({ "id": id, "title": title, "release_date": date, "vote_count": 100 });
    let results = match query["query"].as_str() {
        "Heat" => vec![heat()],
        "Twin" => vec![film(949, "Twin", "2000-01-01"), film(950, "Twin", "2000-05-01")],
        _ => vec![],
    };
    Json(json!({ "page": 1, "total_pages": 1, "results": results }))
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

pub async fn fake_tmdb() -> String {
    let router = Router::new().route("/{kind}/{id}", get(title)).route("/search/multi", get(search))
        .route("/search/movie", get(search_films))
        .route("/find/{id}", get(find))
        .route("/{kind}/{id}/watch/providers", get(providers))
        .route("/{kind}/{id}/images", get(|| async { Json(json!({ "posters": [{ "file_path": "/heat.jpg" }, { "file_path": "/heat-2.jpg" }, { "file_path": "/x.svg" }] })) }))
        // Statt eines Bildes die Adresse, damit der Test sieht, was geholt wurde.
        .route("/t/p/{size}/{file}", get(|uri: axum::http::Uri| async move { Json(uri.path().to_string()) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    base
}

pub async fn app(name: &'static str) -> (Movies, Router) {
    app_with(name, fake_tmdb().await).await
}

pub async fn app_with(name: &'static str, tmdb: String) -> (Movies, Router) {
    crate::build(config(name), Tmdb::new(tmdb.clone(), tmdb, Some("kurz".into())).unwrap(), Some(Jellyseerr::new("https://anfragen.example"))).await.unwrap()
}
