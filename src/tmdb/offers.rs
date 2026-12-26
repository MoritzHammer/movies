//! Wo Titel in Deutschland laufen und welche Dienste es gibt. Die Daten stammen von JustWatch.

use std::collections::HashMap;

use bauhaus_kit::AppResult;
use serde::{Deserialize, Serialize};

use super::{is_image_path, Kind, Tmdb, GERMAN};

/// Wo ein Titel in Deutschland läuft. Die Daten stammen von JustWatch.
#[derive(Debug, Default, Serialize)]
pub struct Providers {
    pub link: Option<String>,
    pub subscription: Vec<Provider>,
    pub free: Vec<Provider>,
    pub buy: Vec<Provider>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    #[serde(rename(deserialize = "provider_id"), skip_serializing)]
    pub id: i64,
    #[serde(rename(deserialize = "provider_name"))]
    pub name: String,
    #[serde(rename(deserialize = "logo_path"))]
    pub logo: Option<String>,
}

#[derive(Deserialize)]
struct ByCountry {
    results: HashMap<String, Offers>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Offers {
    link: Option<String>,
    flatrate: Vec<Provider>,
    free: Vec<Provider>,
    ads: Vec<Provider>,
    rent: Vec<Provider>,
    buy: Vec<Provider>,
}

/// Die Fassung mit Werbung heißt bei TMDB eigens, etwa „Netflix Standard with Ads“. Hier zählt sie als derselbe Dienst.
pub fn plain_name(name: &str) -> &str {
    name.strip_suffix(" with Ads").map_or(name, |n| n.strip_suffix(" Standard").unwrap_or(n))
}

/// Jeder Anbieter einmal. Die Fassung mit Werbung entfällt, wenn es ihn auch ohne gibt.
fn distinct(all: Vec<Provider>) -> Vec<Provider> {
    let mut out: Vec<Provider> = vec![];
    for mut provider in all {
        provider.logo = provider.logo.filter(|l| is_image_path(l));
        let plain = plain_name(&provider.name);
        match out.iter_mut().find(|p| plain_name(&p.name) == plain) {
            Some(known) if provider.name == plain => *known = provider,
            Some(_) => {}
            None => out.push(provider),
        }
    }
    out
}

/// Läden, in denen man nur leiht oder kauft. In der Auswahl der eigenen Dienste wären sie irreführend:
/// Apple TV, Google Play, Amazon Video, maxdome Store, Microsoft Store, Sky Store.
const SHOPS: [i64; 6] = [2, 3, 10, 20, 68, 130];

#[derive(Deserialize)]
struct ServiceList {
    results: Vec<RawService>,
}

#[derive(Deserialize)]
struct RawService {
    #[serde(flatten)]
    provider: Provider,
    display_priority: Option<i64>,
    #[serde(default)]
    display_priorities: HashMap<String, i64>,
}

impl Tmdb {
    /// Anbieter in Deutschland. Fehlt der Eintrag, läuft der Titel dort nirgends.
    pub async fn providers(&self, kind: Kind, id: i64) -> AppResult<Providers> {
        super::known(id)?;
        let mut found: ByCountry = self.get(&format!("/{}/{id}/watch/providers", kind.path()), &[]).await?;
        let offers = found.results.remove("DE").unwrap_or_default();
        Ok(Providers {
            link: offers.link.filter(|l| l.starts_with("https://www.themoviedb.org/")),
            subscription: distinct(offers.flatrate),
            free: distinct([offers.free, offers.ads].concat()),
            buy: distinct([offers.rent, offers.buy].concat()),
        })
    }

    /// Alle Dienste in Deutschland, die bekanntesten zuerst.
    pub async fn services(&self) -> AppResult<Vec<Provider>> {
        let query = [("watch_region", "DE"), GERMAN];
        let (films, shows): (ServiceList, ServiceList) = tokio::try_join!(self.get("/watch/providers/movie", &query), self.get("/watch/providers/tv", &query))?;
        let mut all: Vec<(i64, Provider)> = films
            .results
            .into_iter()
            .chain(shows.results)
            .filter(|s| !SHOPS.contains(&s.provider.id))
            .map(|s| (s.display_priorities.get("DE").copied().or(s.display_priority).unwrap_or(i64::MAX), s.provider))
            .collect();
        all.sort_by_key(|(priority, _)| *priority);
        Ok(all.into_iter().map(|(_, p)| Provider { logo: p.logo.filter(|l| is_image_path(l)), ..p }).collect())
    }
}
