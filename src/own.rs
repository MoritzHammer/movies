//! Eigene Titel: Filme und Serien, die es bei TMDB nicht gibt. Nur wer sie angelegt hat, sieht sie.
//! Ihre Nummer liegt unter null, so stoßen sie nie mit einer von TMDB zusammen.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{post, put},
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser};
use serde::Deserialize;

use crate::{
    diary::found,
    tmdb::{Kind, Title},
    Movies,
};

const MAX_NAME: usize = 200;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/titles/{kind}", post(create)).route("/titles/{kind}/{tmdb_id}", put(update)).with_state(app)
}

pub fn is_own(tmdb_id: i64) -> bool {
    tmdb_id < 0
}

#[derive(Deserialize)]
struct Facts {
    title: String,
    year: Option<i64>,
    /// Minuten, bei Serien je Folge.
    runtime: Option<i64>,
    /// Nur bei Serien.
    seasons: Option<i64>,
}

impl Facts {
    fn check(mut self, kind: Kind) -> AppResult<Self> {
        self.title = self.title.trim().to_string();
        if self.title.is_empty() || self.title.chars().count() > MAX_NAME {
            return Err(AppError::bad("Der Titel braucht 1 bis 200 Zeichen."));
        }
        if self.year.is_some_and(|y| !(1870..2100).contains(&y)) {
            return Err(AppError::bad("Das Jahr liegt zwischen 1870 und 2099."));
        }
        if self.runtime.is_some_and(|r| !(1..=2000).contains(&r)) {
            return Err(AppError::bad("Die Laufzeit liegt zwischen 1 und 2000 Minuten."));
        }
        if self.seasons.is_some_and(|s| !(1..=100).contains(&s)) {
            return Err(AppError::bad("Eine Serie hat 1 bis 100 Staffeln."));
        }
        self.seasons = self.seasons.filter(|_| kind == Kind::Serie);
        Ok(self)
    }
}

async fn create(State(app): State<Movies>, user: CurrentUser, Path(kind): Path<Kind>, Json(facts): Json<Facts>) -> AppResult<(StatusCode, Json<Title>)> {
    let facts = facts.check(kind)?;
    let title = sqlx::query_as(
        "INSERT INTO titles (kind, tmdb_id, title, original_title, year, runtime, seasons, owner_id)
         VALUES (?1, (SELECT MIN(0, COALESCE(MIN(tmdb_id), 0)) - 1 FROM titles), ?2, ?2, ?3, ?4, ?5, ?6) RETURNING *",
    )
    .bind(kind)
    .bind(facts.title)
    .bind(facts.year)
    .bind(facts.runtime)
    .bind(facts.seasons)
    .bind(user.id)
    .fetch_one(&app.kit.db)
    .await?;
    Ok((StatusCode::CREATED, Json(title)))
}

async fn update(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>, Json(facts): Json<Facts>) -> AppResult<StatusCode> {
    let facts = facts.check(kind)?;
    let done = sqlx::query("UPDATE titles SET title = ?1, original_title = ?1, year = ?2, runtime = ?3, seasons = ?4 WHERE kind = ?5 AND tmdb_id = ?6 AND owner_id = ?7")
        .bind(facts.title)
        .bind(facts.year)
        .bind(facts.runtime)
        .bind(facts.seasons)
        .bind(kind)
        .bind(tmdb_id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

/// Nummer eines eigenen Titels in der Datenbank. Fremde gibt es nicht.
pub async fn title_id(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<i64> {
    let id = sqlx::query_scalar("SELECT id FROM titles WHERE kind = ? AND tmdb_id = ? AND owner_id = ?").bind(kind).bind(tmdb_id).bind(user.id).fetch_optional(&app.kit.db).await?;
    id.ok_or(AppError::NotFound)
}

pub async fn title(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<Title> {
    let title = sqlx::query_as("SELECT * FROM titles WHERE kind = ? AND tmdb_id = ? AND owner_id = ?").bind(kind).bind(tmdb_id).bind(user.id).fetch_optional(&app.kit.db).await?;
    title.ok_or(AppError::NotFound)
}

/// Eigene Titel, in deren Namen alle Wörter vorkommen: erst die, bei denen sie Wortanfänge sind, dann die übrigen.
/// So steht bei „heat“ nicht das Puppentheater vorn. Entferntes und Berichtigtes findet man nicht mehr.
pub async fn search(app: &Movies, user: &CurrentUser, query: &str) -> AppResult<(Vec<Title>, Vec<Title>)> {
    let all: Vec<Title> = sqlx::query_as(
        "SELECT * FROM titles t WHERE owner_id = ?1 AND NOT EXISTS (SELECT 1 FROM corrections c WHERE c.user_id = ?1 AND c.title_id = t.id) ORDER BY title, id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let query = query.to_lowercase();
    let words = |test: fn(&str, &str) -> bool, title: &Title| {
        let name = title.title.to_lowercase();
        query.split_whitespace().all(|word| test(&name, word))
    };
    let inside = |name: &str, word: &str| name.contains(word);
    let begins = |name: &str, word: &str| name.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(word));
    Ok(all.into_iter().filter(|title| words(inside, title)).partition(|title| words(begins, title)))
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::{app, app_with, UNREACHABLE};

    const HOLIDAY: &str = "/api/titles/film/-1";

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("eigene").await;
        let (status, own) = call(&app, "alice", "POST", "/api/titles/film", Some(json!({ "title": " Urlaub in Rom ", "year": 2019, "runtime": 45, "seasons": 3 }))).await;
        assert_eq!((status, &own["tmdb_id"], &own["title"], &own["seasons"]), (201, &json!(-1), &json!("Urlaub in Rom"), &Value::Null));
        assert_eq!(call(&app, "bob", "POST", "/api/titles/film", Some(json!({ "title": "Bobs Film" }))).await.1["tmdb_id"], -2);

        let viewing = json!({ "kind": "film", "tmdb_id": -1, "watched_on": "2026-01-02", "rating": 9 });
        for (method, path, body) in [
            ("GET", HOLIDAY.to_string(), None),
            ("PUT", HOLIDAY.to_string(), Some(json!({ "title": "Meins" }))),
            ("GET", format!("{HOLIDAY}/ratings"), None),
            ("POST", "/api/diary".into(), Some(viewing.clone())),
            ("POST", "/api/watchlist".into(), Some(json!({ "kind": "film", "tmdb_id": -1 }))),
            ("PUT", "/api/favorites/film".into(), Some(json!({ "tmdb_ids": [-1] }))),
            ("PUT", format!("{HOLIDAY}/poster"), Some(json!({ "path": null }))),
        ] {
            let status = call(&app, "bob", method, &path, body).await.0;
            assert!(status == 404, "{method} {path}: {status}");
        }
        call(&app, "bob", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02" }))).await;
        assert_eq!(call(&app, "bob", "PUT", "/api/titles/film/949/mine", Some(json!({ "kind": "film", "tmdb_id": -1 }))).await.0, 404);
        assert_eq!(call(&app, "bob", "GET", "/api/search?q=urlaub", None).await.1["results"], json!([]));

        assert_eq!(call(&app, "alice", "POST", "/api/diary", Some(viewing)).await.0, 201);
        let (status, page) = call(&app, "alice", "GET", HOLIDAY, None).await;
        assert_eq!((status, &page["title"], &page["jellyseerr"], &page["viewings"][0]["rating"]), (200, &json!("Urlaub in Rom"), &Value::Null, &json!(9)));
        assert_eq!(call(&app, "alice", "PUT", HOLIDAY, Some(json!({ "title": "Rom 2019", "year": 2019 }))).await.0, 204);
        assert_eq!(call(&app, "alice", "GET", "/api/diary", None).await.1[0]["title"], "Rom 2019");
    }

    #[tokio::test]
    async fn wortanfaenge_stehen_vor_tmdb_der_rest_dahinter() {
        let (_, app) = app("eigene-suche").await;
        for title in ["Puppentheater", "Der Heat-Abend"] {
            call(&app, "alice", "POST", "/api/titles/film", Some(json!({ "title": title }))).await;
        }
        let (_, found) = call(&app, "alice", "GET", "/api/search?q=heat", None).await;
        let names: Vec<&str> = found["results"].as_array().unwrap().iter().map(|hit| hit["title"].as_str().unwrap()).collect();
        assert_eq!((names[0], names[1], *names.last().unwrap()), ("Der Heat-Abend", "Heat", "Puppentheater"));
    }

    #[tokio::test]
    async fn geht_ohne_tmdb_und_wird_gefunden() {
        let (movies, app) = app_with("eigene-ausfall", UNREACHABLE.into()).await;
        for bad in [json!({ "title": " " }), json!({ "title": "A", "year": 12 }), json!({ "title": "A", "seasons": 0 }), json!({ "title": "A", "runtime": -5 })] {
            assert_eq!(call(&app, "alice", "POST", "/api/titles/serie", Some(bad)).await.0, 400);
        }
        assert_eq!(call(&app, "alice", "POST", "/api/titles/serie", Some(json!({ "title": "Öffis bei Nacht", "seasons": 2 }))).await.0, 201);
        let (status, found) = call(&app, "alice", "GET", "/api/search?q=nacht%20%C3%B6ffis", None).await;
        assert_eq!((status, &found["results"][0]["title"], found["problem"].is_string()), (200, &json!("Öffis bei Nacht"), true));
        assert_eq!(call(&app, "alice", "GET", "/api/search?q=acht", None).await.0, 200);
        assert_eq!(call(&app, "alice", "GET", "/api/search?q=nichts", None).await.0, 502);
        for path in ["/api/titles/serie/-1/providers", "/api/titles/serie/-1/posters"] {
            assert_eq!(call(&app, "alice", "GET", path, None).await.0, 404, "TMDB wird nicht gefragt: {path}");
        }
        assert_eq!(call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": -1 }))).await.0, 201);
        assert_eq!(call(&app, "alice", "DELETE", "/api/titles/serie/-1/mine", None).await.0, 204);
        assert_eq!(call(&app, "alice", "GET", "/api/search?q=nacht", None).await.0, 502);

        // Der Nutzer geht, seine Titel gehen mit.
        sqlx::query("DELETE FROM users").execute(&movies.kit.db).await.unwrap();
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM titles").fetch_one(&movies.kit.db).await.unwrap(), 0);
    }
}
