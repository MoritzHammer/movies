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

use crate::{tmdb::Tmdb, Movies};

/// Dort antwortet niemand, wie bei einem Ausfall.
pub const UNREACHABLE: &str = "http://127.0.0.1:1";

fn heat() -> Value {
    json!({ "adult": false, "id": 949, "imdb_id": "tt0113277", "title": "Heat", "original_title": "Heat", "original_language": "en",
        "overview": "", "release_date": "1995-12-15", "poster_path": "/heat.jpg", "vote_average": 7.9 })
}

fn allowed(headers: &HeaderMap, query: &HashMap<String, String>) -> bool {
    let token = headers.get("authorization").is_some_and(|v| v == "Bearer lang.mit.punkten");
    token || query.get("api_key").is_some_and(|k| k == "kurz")
}

async fn film(Path(id): Path<i64>, Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    if !allowed(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "status_code": 7, "success": false })));
    }
    match id {
        949 => (StatusCode::OK, Json(heat())),
        _ => (StatusCode::NOT_FOUND, Json(json!({ "status_code": 34, "success": false }))),
    }
}

async fn search(Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    if !allowed(&headers, &query) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "status_code": 7, "success": false })));
    }
    let undated = json!({ "id": 1, "title": "Heat 3", "original_title": "Heat 3", "release_date": "", "poster_path": null });
    let page: u32 = query["page"].parse().unwrap();
    (StatusCode::OK, Json(json!({ "page": page, "total_pages": 2, "total_results": 4, "results": [heat(), undated] })))
}

pub async fn fake_tmdb() -> String {
    let router = Router::new().route("/movie/{id}", get(film)).route("/search/movie", get(search));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    base
}

pub async fn app(name: &'static str) -> (Movies, Router) {
    app_with(name, fake_tmdb().await).await
}

pub async fn app_with(name: &'static str, tmdb: String) -> (Movies, Router) {
    crate::build(config(name), Tmdb::new(tmdb, Some("kurz".into())).unwrap()).await.unwrap()
}
