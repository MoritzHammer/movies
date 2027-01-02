//! Einziger Weg zu OMDb: Bewertungen von IMDb und Rotten Tomatoes. Der Schlüssel steht weder in Antworten noch im Log.

use std::time::Duration;

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use bauhaus_kit::{config::var, AppResult, CurrentUser};
use reqwest::{redirect::Policy, Client};
use serde::{Deserialize, Serialize};

use crate::{titles, tmdb::Kind, Movies};

const API: &str = "https://www.omdbapi.com/";
const KEY_REJECTED: &str = "OMDb lehnt den Schlüssel ab. Bitte OMDB_API_KEY in der .env prüfen.";

pub struct Omdb {
    http: Client,
    base: String,
    key: String,
}

#[derive(Debug, Default, PartialEq, Serialize, sqlx::FromRow)]
pub struct Ratings {
    /// 0 bis 10
    pub imdb: Option<f64>,
    /// Prozent
    pub rotten_tomatoes: Option<i64>,
}

#[derive(Debug, PartialEq)]
enum Failure {
    KeyRejected,
    /// Ausfall, Tageslimit oder Titel dort unbekannt.
    Other,
}

/// OMDb schickt alles als Text, Fehlendes als „N/A“.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Raw {
    response: String,
    error: Option<String>,
    #[serde(rename = "imdbRating")]
    imdb_rating: Option<String>,
    #[serde(default)]
    ratings: Vec<RawRating>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawRating {
    source: String,
    value: String,
}

impl Raw {
    fn into_ratings(self) -> Ratings {
        let tomatoes = self.ratings.iter().find(|r| r.source == "Rotten Tomatoes");
        Ratings {
            imdb: self.imdb_rating.and_then(|r| r.parse().ok()).filter(|r| (0.0..=10.0).contains(r)),
            rotten_tomatoes: tomatoes.and_then(|r| r.value.strip_suffix('%')?.parse().ok()).filter(|r| (0..=100).contains(r)),
        }
    }
}

impl Omdb {
    /// Ohne `OMDB_API_KEY` fehlen die beiden Bewertungen einfach. `OMDB_API_URL` ist nur für Tests gedacht.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        var("OMDB_API_KEY").map(|key| Self::new(var("OMDB_API_URL").unwrap_or_else(|| API.into()), key)).transpose()
    }

    pub fn new(base: String, key: String) -> anyhow::Result<Self> {
        let http = Client::builder().timeout(Duration::from_secs(10)).redirect(Policy::none()).build()?;
        Ok(Self { http, base, key })
    }

    async fn ratings(&self, imdb_id: &str) -> Result<Ratings, Failure> {
        // without_url, weil der Schlüssel in der Adresse steht.
        let failed = |err: reqwest::Error| {
            tracing::warn!(error = ?err.without_url(), "omdb request failed");
            Failure::Other
        };
        let resp = self.http.get(&self.base).query(&[("i", imdb_id), ("apikey", &self.key)]).send().await.map_err(failed)?;
        // Auch Fehler kommen als JSON. 401 heißt falscher Schlüssel oder Tageslimit, das trennt nur der Text.
        let raw: Raw = resp.json().await.map_err(failed)?;
        if raw.response == "True" {
            return Ok(raw.into_ratings());
        }
        let error = raw.error.unwrap_or_default();
        tracing::warn!(error, imdb_id, "omdb answered with an error");
        Err(if error.contains("API key") { Failure::KeyRejected } else { Failure::Other })
    }
}

#[derive(Default, Serialize)]
struct Answer {
    #[serde(flatten)]
    ratings: Ratings,
    /// Nur wenn auf dem Server etwas zu tun ist.
    hint: Option<&'static str>,
}

pub fn routes(app: Movies) -> Router {
    Router::new().route("/titles/{kind}/{tmdb_id}/ratings", get(show)).with_state(app)
}

async fn show(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<Json<Answer>> {
    let Some(imdb_id) = titles::current(&app, &user, kind, tmdb_id).await?.imdb_id else { return Ok(Json(Answer::default())) };
    let (ratings, hint) = ratings_of(&app, &imdb_id).await?;
    Ok(Json(Answer { ratings, hint }))
}

/// Fragt je Titel höchstens einmal am Tag, denn kostenlos sind 1.000 Anfragen täglich.
/// Bei einem Ausfall gelten die gespeicherten Werte.
/// Der Hinweis kommt nur, wenn auf dem Server etwas zu tun ist.
pub async fn ratings_of(app: &Movies, imdb_id: &str) -> AppResult<(Ratings, Option<&'static str>)> {
    let Some(omdb) = &app.omdb else { return Ok((Ratings::default(), None)) };
    let fresh = sqlx::query_as("SELECT imdb, rotten_tomatoes FROM outside_ratings WHERE imdb_id = ? AND fetched_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day')")
        .bind(imdb_id)
        .fetch_optional(&app.kit.db)
        .await?;
    if let Some(ratings) = fresh {
        return Ok((ratings, None));
    }
    match omdb.ratings(imdb_id).await {
        Ok(ratings) => {
            sqlx::query(
                "INSERT INTO outside_ratings (imdb_id, imdb, rotten_tomatoes) VALUES (?, ?, ?)
                 ON CONFLICT (imdb_id) DO UPDATE SET imdb = excluded.imdb, rotten_tomatoes = excluded.rotten_tomatoes, fetched_at = excluded.fetched_at",
            )
            .bind(imdb_id)
            .bind(ratings.imdb)
            .bind(ratings.rotten_tomatoes)
            .execute(&app.kit.db)
            .await?;
            Ok((ratings, None))
        }
        Err(failure) => {
            let stored: Option<Ratings> = sqlx::query_as("SELECT imdb, rotten_tomatoes FROM outside_ratings WHERE imdb_id = ?").bind(imdb_id).fetch_optional(&app.kit.db).await?;
            Ok((stored.unwrap_or_default(), (failure == Failure::KeyRejected).then_some(KEY_REJECTED)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{app, app_with_omdb, fake_omdb, UNREACHABLE};
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    const HEAT: &str = "/api/titles/film/949/ratings";

    async fn ratings(app: &Router, path: &str) -> Value {
        let (status, body) = call(app, "alice", "GET", path, None).await;
        assert_eq!(status, 200);
        body
    }

    #[tokio::test]
    async fn bewertungen_kommen_und_fehlende_bleiben_leer() {
        let (_, app) = app("omdb").await;
        assert_eq!(ratings(&app, HEAT).await, json!({ "imdb": 8.3, "rotten_tomatoes": 84, "hint": null }));
        assert_eq!(ratings(&app, "/api/titles/serie/1396/ratings").await, json!({ "imdb": 9.5, "rotten_tomatoes": null, "hint": null }));
    }

    #[tokio::test]
    async fn gespeichertes_gilt_einen_tag_und_bei_ausfall_weiter() {
        for (name, age, expected) in [("omdb-frisch", "-23 hours", 5.0), ("omdb-alt", "-2 days", 8.3)] {
            let (movies, app) = app(name).await;
            store(&movies, age).await;
            assert_eq!(ratings(&app, HEAT).await["imdb"], expected, "{name}");
        }
        let (movies, app) = app_with_omdb("omdb-ausfall", Some(Omdb::new(UNREACHABLE.into(), "test".into()).unwrap())).await;
        assert_eq!(ratings(&app, HEAT).await, json!({ "imdb": null, "rotten_tomatoes": null, "hint": null }));
        store(&movies, "-2 days").await;
        assert_eq!(ratings(&app, HEAT).await["imdb"], 5.0);
    }

    async fn store(movies: &Movies, age: &str) {
        sqlx::query("INSERT INTO outside_ratings (imdb_id, imdb, fetched_at) VALUES ('tt0113277', 5.0, strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?))")
            .bind(age)
            .execute(&movies.kit.db)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn ohne_schluessel_leer_bei_falschem_ein_hinweis_bei_limit_nichts() {
        let (_, app) = app_with_omdb("omdb-ohne", None).await;
        assert_eq!(ratings(&app, HEAT).await, json!({ "imdb": null, "rotten_tomatoes": null, "hint": null }));
        for (name, key, hint) in [("omdb-falsch", "geheim", json!(KEY_REJECTED)), ("omdb-limit", "limit", Value::Null)] {
            let (_, app) = app_with_omdb(name, Some(Omdb::new(fake_omdb().await, key.into()).unwrap())).await;
            assert_eq!(ratings(&app, HEAT).await, json!({ "imdb": null, "rotten_tomatoes": null, "hint": hint }));
        }
    }

    #[test]
    fn unlesbare_werte_zaehlen_als_fehlend() {
        let raw = json!({ "Response": "True", "imdbRating": "N/A", "Ratings": [{ "Source": "Rotten Tomatoes", "Value": "250%" }] });
        assert_eq!(serde_json::from_value::<Raw>(raw).unwrap().into_ratings(), Ratings::default());
        assert_eq!(serde_json::from_value::<Raw>(json!({ "Response": "True" })).unwrap().into_ratings(), Ratings::default());
    }
}
