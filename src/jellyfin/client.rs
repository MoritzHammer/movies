//! Einziger Weg zu Jellyfin, immer mit dem Konto des Nutzers und nur lesend. Weder Passwort noch Token
//! stehen in Fehlern oder im Log.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::Duration,
};

use bauhaus_kit::config::var;
use reqwest::{redirect::Policy, Client, RequestBuilder, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::tmdb::Kind;

/// Warum es nicht geklappt hat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Failure {
    /// Name, Passwort oder Token gelten dort nicht.
    Rejected,
    /// Das Konto ist dort gesperrt oder gerade nicht erlaubt.
    Blocked,
    Down,
}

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

/// Die Anmeldung eines Nutzers. Ohne `Debug`, damit der Token nicht aus Versehen im Log landet.
#[derive(Clone, sqlx::FromRow)]
pub struct Session {
    pub account_id: String,
    /// Eigene Kennung je Anmeldung, denn Jellyfin lässt je Gerät nur einen Token gelten.
    pub device: String,
    pub token: String,
}

pub struct Jellyfin {
    http: Client,
    base: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Login {
    user: Account,
    access_token: String,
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
    /// url ist die Adresse, die auch im Browser geht. Ohne http davor gilt https.
    pub fn new(url: &str) -> anyhow::Result<Self> {
        let url = url.trim().trim_end_matches('/');
        let base = if url.starts_with("http://") || url.starts_with("https://") { url.into() } else { format!("https://{url}") };
        let http = Client::builder().connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(30)).redirect(Policy::none()).build()?;
        Ok(Self { http, base })
    }

    pub fn from_env() -> anyhow::Result<Option<Self>> {
        var("JELLYFIN_URL").map(|url| Self::new(&url)).transpose()
    }

    /// Meldet an und gibt die Anmeldung samt Namen dort zurück.
    pub async fn login(&self, device: String, username: &str, password: &str) -> Result<(Session, String), Failure> {
        let request = self.http.post(format!("{}/Users/AuthenticateByName", self.base)).json(&serde_json::json!({ "Username": username, "Pw": password }));
        let Login { user, access_token } = read(send(request, &device, None).await?).await?;
        Ok((Session { account_id: user.id, device, token: access_token }, user.name))
    }

    /// Macht den Token dort ungültig.
    pub async fn logout(&self, session: &Session) -> Result<(), Failure> {
        send(self.http.post(format!("{}/Sessions/Logout", self.base)), &session.device, Some(&session.token)).await.map(drop)
    }

    /// Alles, was dieses Konto gesehen hat.
    pub async fn plays(&self, session: &Session) -> Result<Vec<Play>, Failure> {
        let films = self.items(session, "Movie", &[("isPlayed", "true"), ("fields", "ProviderIds")]).await?;
        let episodes = self.items(session, "Episode", &[("isPlayed", "true")]).await?;
        let shows = if episodes.is_empty() { vec![] } else { self.items(session, "Series", &[("fields", "ProviderIds")]).await? };
        Ok(films_and_seasons(&films, &episodes, &shows))
    }

    /// Alles, was dieses Konto sehen darf und eine Nummer von TMDB hat.
    pub async fn library(&self, session: &Session) -> Result<HashSet<(Kind, i64)>, Failure> {
        let extra = [("fields", "ProviderIds"), ("enableUserData", "false")];
        let mut found = HashSet::new();
        for (kind, name) in [(Kind::Film, "Movie"), (Kind::Serie, "Series")] {
            found.extend(self.items(session, name, &extra).await?.iter().filter_map(|i| Some((kind, i.tmdb_id()?))));
        }
        Ok(found)
    }

    async fn items(&self, session: &Session, kind: &str, extra: &[(&str, &str)]) -> Result<Vec<Item>, Failure> {
        let base = [("userId", session.account_id.as_str()), ("recursive", "true"), ("includeItemTypes", kind), ("enableImages", "false")];
        let request = self.http.get(format!("{}/Items", self.base)).query(&[&base, extra].concat());
        read::<Items>(send(request, &session.device, Some(&session.token)).await?).await.map(|found| found.items)
    }
}

fn down(err: reqwest::Error) -> Failure {
    tracing::warn!(error = ?err.without_url(), "jellyfin request failed");
    Failure::Down
}

async fn send(request: RequestBuilder, device: &str, token: Option<&str>) -> Result<reqwest::Response, Failure> {
    let token = token.map(|t| format!(", Token=\"{t}\"")).unwrap_or_default();
    let header = format!("MediaBrowser Client=\"Movies\", Device=\"Movies\", DeviceId=\"{device}\", Version=\"{}\"{token}", env!("CARGO_PKG_VERSION"));
    let answer = request.header("Authorization", header).send().await.map_err(down)?;
    match answer.status() {
        StatusCode::UNAUTHORIZED => Err(Failure::Rejected),
        StatusCode::FORBIDDEN => Err(Failure::Blocked),
        status if !status.is_success() => {
            tracing::warn!(%status, "jellyfin answered with an error");
            Err(Failure::Down)
        }
        _ => Ok(answer),
    }
}

async fn read<T: DeserializeOwned>(answer: reqwest::Response) -> Result<T, Failure> {
    answer.json().await.map_err(down)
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
}
