//! Einziger Weg zur TMDB-API. Der Schlüssel bleibt hier: Er steht weder in Antworten noch im Log.

use std::time::Duration;

use bauhaus_kit::{config::var, AppError, AppResult};
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{de::DeserializeOwned, Deserialize};

/// Plakate lädt der Browser direkt von dort.
pub const IMAGE_HOST: &str = "https://image.tmdb.org";
const API: &str = "https://api.themoviedb.org/3";

pub struct Tmdb {
    http: Client,
    base: String,
    key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Page {
    pub page: u32,
    pub total_pages: u32,
    pub results: Vec<Film>,
}

#[derive(Debug, Deserialize)]
pub struct Film {
    pub id: i64,
    /// Nur in der Einzelabfrage enthalten, nicht in der Suche.
    pub imdb_id: Option<String>,
    pub title: String,
    pub original_title: String,
    release_date: Option<String>,
    pub poster_path: Option<String>,
}

impl Film {
    /// Bei unbekanntem Datum schickt TMDB einen leeren Text oder gar nichts.
    pub fn year(&self) -> Option<i64> {
        self.release_date.as_deref()?.get(..4)?.parse().ok()
    }
}

impl Tmdb {
    /// `TMDB_API_URL` ist nur für Tests gedacht.
    pub fn from_env() -> anyhow::Result<Self> {
        Self::new(var("TMDB_API_URL").unwrap_or_else(|| API.into()), var("TMDB_API_KEY"))
    }

    pub fn new(base: String, key: Option<String>) -> anyhow::Result<Self> {
        let http = Client::builder().timeout(Duration::from_secs(10)).redirect(Policy::none()).build()?;
        Ok(Self { http, base, key })
    }

    pub async fn search(&self, query: &str, page: u32) -> AppResult<Page> {
        self.get("/search/movie", &[("query", query), ("page", &page.to_string()), ("include_adult", "false")]).await
    }

    pub async fn film(&self, id: i64) -> AppResult<Film> {
        self.get(&format!("/movie/{id}"), &[]).await
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> AppResult<T> {
        let key = self.key.as_deref().ok_or_else(|| AppError::Upstream("Die Suche braucht noch den TMDB_API_KEY in der .env auf dem Server.".into()))?;
        let request = self.http.get(format!("{}{path}", self.base)).query(query).query(&[("language", "de-DE")]);
        // TMDB vergibt zwei Arten: einen kurzen Schlüssel für die Adresse und ein langes Token mit Punkten.
        let request = if key.contains('.') { request.bearer_auth(key) } else { request.query(&[("api_key", key)]) };

        // without_url, weil der kurze Schlüssel in der Adresse steht.
        let unreachable = |err: reqwest::Error| {
            tracing::warn!(error = ?err.without_url(), path, "tmdb request failed");
            AppError::Upstream("TMDB ist gerade nicht erreichbar. Versuch es später noch einmal.".into())
        };
        let resp = request.send().await.map_err(unreachable)?;
        match resp.status() {
            StatusCode::NOT_FOUND => Err(AppError::NotFound),
            StatusCode::UNAUTHORIZED => Err(AppError::Upstream("TMDB lehnt den Schlüssel ab. Bitte TMDB_API_KEY in der .env prüfen.".into())),
            status if !status.is_success() => {
                tracing::warn!(%status, path, "tmdb answered with an error");
                Err(AppError::Upstream("TMDB antwortet gerade nicht richtig. Versuch es später noch einmal.".into()))
            }
            _ => resp.json().await.map_err(unreachable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fake_tmdb;

    #[tokio::test]
    async fn beide_arten_von_schluesseln_gehen() {
        let base = fake_tmdb().await;
        for key in ["kurz", "lang.mit.punkten"] {
            let tmdb = Tmdb::new(base.clone(), Some(key.into())).unwrap();
            assert_eq!(tmdb.film(949).await.unwrap().title, "Heat", "{key}");
        }
    }

    #[tokio::test]
    async fn fehler_nennen_die_ursache_aber_nie_den_schluessel() {
        let base = fake_tmdb().await;
        for (base, key, expected) in [
            (base.as_str(), None, "TMDB_API_KEY"),
            (base.as_str(), Some("falsch"), "lehnt den Schlüssel ab"),
            ("http://127.0.0.1:1", Some("geheim"), "nicht erreichbar"),
        ] {
            let tmdb = Tmdb::new(base.into(), key.map(Into::into)).unwrap();
            let text = tmdb.film(949).await.unwrap_err().to_string();
            assert!(text.contains(expected), "{text}");
            assert!(!text.contains("geheim"));
        }
    }

    #[test]
    fn jahr_darf_fehlen() {
        let year = |date: Option<&str>| Film { id: 1, imdb_id: None, title: String::new(), original_title: String::new(), release_date: date.map(Into::into), poster_path: None }.year();
        assert_eq!(year(Some("1995-12-15")), Some(1995));
        assert_eq!(year(Some("")), None);
        assert_eq!(year(None), None);
    }
}
