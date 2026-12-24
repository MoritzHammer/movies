//! Einziger Weg zu Jellyfin, nur lesend. Der Schlüssel darf dort alles, deshalb bleibt er hier:
//! Er steht weder in Antworten noch im Log. Jeder Nutzer bekommt nur das eigene Jellyfin-Konto zu sehen.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use bauhaus_kit::config::var;
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::tmdb::Kind;

/// So viele Sekunden gilt eine Antwort, auch eine misslungene. Sonst fragt jedes Öffnen des Tagebuchs dort nach.
const FRESH: u64 = 5 * 60;
const UNREACHABLE: &str = "Jellyfin ist gerade nicht erreichbar.";

/// Gesehen laut Jellyfin. Bei Serien je Staffel, mit der Zahl der gesehenen Folgen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Play {
    pub kind: Kind,
    pub tmdb_id: i64,
    pub season: Option<i64>,
    pub episodes: usize,
    /// Zuletzt gesehen, in UTC.
    pub at: String,
}

type Answer = Result<Arc<Vec<Play>>, String>;

pub struct Jellyfin {
    http: Client,
    base: String,
    key: String,
    /// Anmeldename hier zum Namen dort, alles klein geschrieben. Ohne Eintrag gilt derselbe Name.
    names: HashMap<String, String>,
    fresh: Duration,
    cache: Mutex<HashMap<String, (Instant, Answer)>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Account {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Items {
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    id: String,
    #[serde(default)]
    provider_ids: HashMap<String, Option<String>>,
    user_data: Option<UserData>,
    series_id: Option<String>,
    parent_index_number: Option<i64>,
    index_number: Option<i64>,
    /// Bei Doppelfolgen in einer Datei die letzte.
    index_number_end: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserData {
    last_played_date: Option<String>,
}

impl Item {
    fn tmdb_id(&self) -> Option<i64> {
        self.provider_ids.iter().find(|(name, _)| name.eq_ignore_ascii_case("tmdb"))?.1.as_ref()?.parse().ok()
    }

    /// Von Hand als gesehen Markiertes hat manchmal keinen Tag und fällt weg.
    fn played(&self) -> Option<&str> {
        self.user_data.as_ref()?.last_played_date.as_deref()
    }
}

impl Jellyfin {
    /// Ohne `JELLYFIN_URL` und `JELLYFIN_API_KEY` gibt es keine Vorschläge. `JELLYFIN_CACHE_SECONDS` ist nur für Tests gedacht.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        match (var("JELLYFIN_URL"), var("JELLYFIN_API_KEY")) {
            (Some(url), Some(key)) => {
                let mut jellyfin = Self::new(&url, key, &var("JELLYFIN_USERS").unwrap_or_default())?;
                if let Some(seconds) = var("JELLYFIN_CACHE_SECONDS") {
                    jellyfin.fresh = Duration::from_secs(seconds.parse()?);
                }
                Ok(Some(jellyfin))
            }
            (None, None) => Ok(None),
            _ => anyhow::bail!("Für Jellyfin gehören JELLYFIN_URL und JELLYFIN_API_KEY zusammen in die .env."),
        }
    }

    /// users in der Form `moritz=Wohnzimmer,anna=Anna K`.
    pub fn new(url: &str, key: String, users: &str) -> anyhow::Result<Self> {
        let url = url.trim().trim_end_matches('/');
        let base = if url.starts_with("http://") || url.starts_with("https://") { url.into() } else { format!("https://{url}") };
        let mut names = HashMap::new();
        for pair in users.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let Some((here, there)) = pair.split_once('=') else {
                anyhow::bail!("JELLYFIN_USERS braucht die Form anmeldename=jellyfinname, erhalten: '{pair}'");
            };
            names.insert(here.trim().to_lowercase(), there.trim().to_lowercase());
        }
        let http = Client::builder().timeout(Duration::from_secs(10)).redirect(Policy::none()).build()?;
        Ok(Self { http, base, key, names, fresh: Duration::from_secs(FRESH), cache: Mutex::default() })
    }

    /// Alles, was dieser Nutzer dort gesehen hat. Der Fehler ist ein Satz für die Oberfläche.
    pub async fn plays(&self, username: &str) -> Answer {
        let name = username.to_lowercase();
        // Die Sperre bleibt während der Anfrage, damit zwei Ansichten nicht doppelt fragen.
        let mut cache = self.cache.lock().await;
        if let Some((at, answer)) = cache.get(&name) {
            if at.elapsed() < self.fresh {
                return answer.clone();
            }
        }
        let answer = self.load(self.names.get(&name).unwrap_or(&name)).await.map(Arc::new);
        cache.insert(name, (Instant::now(), answer.clone()));
        answer
    }

    async fn load(&self, account: &str) -> Result<Vec<Play>, String> {
        let accounts: Vec<Account> = self.get("/Users", &[]).await?;
        let user = accounts
            .into_iter()
            .find(|a| a.name.to_lowercase() == account)
            .ok_or("In Jellyfin gibt es kein Konto mit deinem Namen. Trag es in der .env unter JELLYFIN_USERS ein.")?;
        let items = async |kind: &str, extra: &[(&str, &str)]| {
            let query = [&[("userId", user.id.as_str()), ("recursive", "true"), ("includeItemTypes", kind), ("enableImages", "false")], extra].concat();
            self.get::<Items>("/Items", &query).await.map(|found| found.items)
        };
        let films = items("Movie", &[("isPlayed", "true"), ("fields", "ProviderIds")]).await?;
        let episodes = items("Episode", &[("isPlayed", "true")]).await?;
        let shows = if episodes.is_empty() { vec![] } else { items("Series", &[("fields", "ProviderIds")]).await? };
        Ok(films_and_seasons(&films, &episodes, &shows))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, String> {
        let failed = |err: reqwest::Error| {
            tracing::warn!(error = ?err.without_url(), path, "jellyfin request failed");
            UNREACHABLE.to_string()
        };
        let resp = self
            .http
            .get(format!("{}{path}", self.base))
            .query(query)
            .header("Authorization", format!("MediaBrowser Client=\"Movies\", Token=\"{}\"", self.key))
            .send()
            .await
            .map_err(failed)?;
        match resp.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err("Jellyfin lehnt den Schlüssel ab. Bitte JELLYFIN_API_KEY in der .env prüfen.".into()),
            status if !status.is_success() => {
                tracing::warn!(%status, path, "jellyfin answered with an error");
                Err(UNREACHABLE.into())
            }
            _ => resp.json().await.map_err(failed),
        }
    }
}

/// Fasst Folgen zu Staffeln zusammen. Specials und Titel ohne Nummer von TMDB fallen weg.
fn films_and_seasons(films: &[Item], episodes: &[Item], shows: &[Item]) -> Vec<Play> {
    let mut plays: Vec<Play> = films
        .iter()
        .filter_map(|f| Some(Play { kind: Kind::Film, tmdb_id: f.tmdb_id()?, season: None, episodes: 0, at: f.played()?.into() }))
        .collect();
    let shows: HashMap<&str, i64> = shows.iter().filter_map(|s| Some((s.id.as_str(), s.tmdb_id()?))).collect();
    let mut seasons: BTreeMap<(i64, i64), (HashSet<i64>, &str)> = BTreeMap::new();
    for e in episodes {
        let (Some(show), Some(season), Some(first)) = (e.series_id.as_deref().and_then(|id| shows.get(id)), e.parent_index_number, e.index_number) else { continue };
        if season < 1 {
            continue;
        }
        let (seen, at) = seasons.entry((*show, season)).or_default();
        seen.extend(first..=e.index_number_end.unwrap_or(first).clamp(first, first + 50));
        *at = e.played().unwrap_or_default().max(at);
    }
    plays.extend(seasons.into_iter().filter(|(_, (_, at))| !at.is_empty()).map(|((tmdb_id, season), (seen, at))| Play {
        kind: Kind::Serie,
        tmdb_id,
        season: Some(season),
        episodes: seen.len(),
        at: at.into(),
    }));
    plays
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fake_jellyfin;

    fn items(value: serde_json::Value) -> Vec<Item> {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn folgen_werden_zu_staffeln() {
        let shows = items(serde_json::json!([{ "Id": "a", "ProviderIds": { "Tmdb": "1396" } }, { "Id": "b", "ProviderIds": { "Tvdb": "5" } }]));
        let episode = |show: &str, season: i64, number: i64, end: Option<i64>, at: Option<&str>| {
            serde_json::json!({ "Id": "x", "SeriesId": show, "ParentIndexNumber": season, "IndexNumber": number, "IndexNumberEnd": end, "UserData": { "LastPlayedDate": at } })
        };
        let episodes = items(serde_json::json!([
            episode("a", 1, 1, None, Some("2026-01-03T20:00:00Z")),
            episode("a", 1, 2, Some(3), Some("2026-01-02T20:00:00Z")),
            episode("a", 1, 1, None, None),
            episode("a", 0, 1, None, Some("2026-01-03T20:00:00Z")),
            episode("a", 2, 1, None, None),
            episode("b", 1, 1, None, Some("2026-01-03T20:00:00Z")),
        ]));
        let found = films_and_seasons(&[], &episodes, &shows);
        assert_eq!(found, [Play { kind: Kind::Serie, tmdb_id: 1396, season: Some(1), episodes: 3, at: "2026-01-03T20:00:00Z".into() }]);
    }

    #[tokio::test]
    async fn jeder_bekommt_nur_sein_konto_und_fehler_nennen_die_ursache() {
        let base = fake_jellyfin().await;
        let jellyfin = Jellyfin::new(&base, "richtig".into(), "bert=Alice").unwrap();
        assert_eq!(jellyfin.plays("ALICE").await.unwrap().len(), jellyfin.plays("bert").await.unwrap().len());
        assert!(jellyfin.plays("bob").await.unwrap().is_empty());
        assert!(jellyfin.plays("carla").await.unwrap_err().contains("JELLYFIN_USERS"));

        for (base, key, expected) in [(base.as_str(), "geheim", "lehnt den Schlüssel ab"), ("http://127.0.0.1:1", "geheim", "nicht erreichbar")] {
            let text = Jellyfin::new(base, key.into(), "").unwrap().plays("alice").await.unwrap_err();
            assert!(text.contains(expected) && !text.contains("geheim"), "{text}");
        }
        assert!(Jellyfin::new(&base, "x".into(), "ohne gleich").is_err());
    }
}
