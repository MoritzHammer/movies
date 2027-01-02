//! Wo Titel in Deutschland laufen und welche Dienste es gibt. Die Daten stammen von JustWatch.

use std::collections::HashMap;

use bauhaus_kit::AppResult;
use serde::{Deserialize, Serialize};

use super::{is_image_path, Kind, Tmdb, GERMAN};

/// Wo ein Titel in Deutschland läuft. Die Daten stammen von JustWatch.
#[derive(Debug, Default, Serialize)]
pub struct Providers {
    pub link: Option<String>,
    pub free: Vec<Priced>,
    pub subscription: Vec<Priced>,
    pub buy: Vec<Priced>,
}

/// Was ein Titel bei einem Anbieter kostet. Preise in Euro nennt TMDB nicht.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cost {
    Free,
    Ads,
    Subscription,
    Rent,
    Buy,
    RentOrBuy,
}

#[derive(Debug, Serialize)]
pub struct Priced {
    #[serde(flatten)]
    pub provider: Provider,
    pub cost: Cost,
    /// Gehört der Dienst zu denen, die der Nutzer gewählt hat?
    pub mine: bool,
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

/// Zwei Listen mit verschiedenen Kosten als eine. `both` gilt für Anbieter, die in beiden stehen.
fn priced(first: (Vec<Provider>, Cost), second: (Vec<Provider>, Cost), both: Cost) -> Vec<Priced> {
    let has = |list: &[Provider], p: &Provider| list.iter().any(|o| plain_name(&o.name) == plain_name(&p.name));
    let (one, mut two) = (distinct(first.0), distinct(second.0));
    let mut out: Vec<Priced> = vec![];
    for provider in one {
        let cost = if has(&two, &provider) { both } else { first.1 };
        two.retain(|p| plain_name(&p.name) != plain_name(&provider.name));
        out.push(Priced { provider, cost, mine: false });
    }
    out.extend(two.into_iter().map(|provider| Priced { provider, cost: second.1, mine: false }));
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
            free: priced((offers.free, Cost::Free), (offers.ads, Cost::Ads), Cost::Free),
            subscription: priced((offers.flatrate, Cost::Subscription), (vec![], Cost::Subscription), Cost::Subscription),
            buy: priced((offers.rent, Cost::Rent), (offers.buy, Cost::Buy), Cost::RentOrBuy),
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
