//! Holt und liest den öffentlichen Feed eines Letterboxd-Tagebuchs. Andere Seiten dort werden nicht gelesen.

use std::time::Duration;

use bauhaus_kit::{config::var, AppError, AppResult};
use reqwest::{redirect::Policy, Client, StatusCode};
use roxmltree::{Document, Node};

use crate::{import::date, tmdb::Kind};

const HOST: &str = "https://letterboxd.com";
/// Üblich sind rund 50 KB, mit langen Kritiken etwas mehr.
const MAX_FEED: usize = 5 * 1024 * 1024;

/// Ein Tagebucheintrag aus dem Feed.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Nummer des Eintrags bei Letterboxd. Sie bleibt, wenn sich Sterne oder Datum ändern.
    pub entry: i64,
    pub kind: Kind,
    pub tmdb_id: i64,
    pub date: String,
    pub rating: Option<i64>,
    /// Titel und Jahr, wie Letterboxd sie nennt.
    pub title: String,
    pub year: Option<i64>,
}

pub struct Feed {
    /// Der Name, den die Person dort anzeigt.
    pub name: Option<String>,
    /// Die neuesten Einträge, älteste zuerst.
    pub items: Vec<Item>,
}

pub struct Letterboxd {
    http: Client,
    base: String,
}

/// Name aus der Eingabe. Auch „@name“ und die Adresse des Profils gehen. Er landet in einer Adresse,
/// deshalb nur die Zeichen, die Letterboxd erlaubt.
pub fn username(input: &str) -> Option<String> {
    let lower = input.trim().to_lowercase();
    let short = lower.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
    let name = short.strip_prefix("letterboxd.com/").unwrap_or(short).trim_start_matches('@').split('/').next()?;
    let valid = (1..=40).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| name.to_string())
}

impl Letterboxd {
    /// `LETTERBOXD_URL` ist nur für Tests gedacht.
    pub fn from_env() -> anyhow::Result<Self> {
        Self::new(var("LETTERBOXD_URL").unwrap_or_else(|| HOST.into()))
    }

    pub fn new(base: String) -> anyhow::Result<Self> {
        let http = Client::builder().timeout(Duration::from_secs(15)).redirect(Policy::none()).user_agent("Movies").build()?;
        Ok(Self { http, base })
    }

    /// NotFound heißt: Diesen Namen gibt es nicht.
    pub async fn feed(&self, username: &str) -> AppResult<Feed> {
        let failed = |err: reqwest::Error| {
            tracing::warn!(error = ?err, "letterboxd request failed");
            AppError::Upstream("Letterboxd ist gerade nicht erreichbar.".into())
        };
        let mut resp = self.http.get(format!("{}/{username}/rss/", self.base)).send().await.map_err(failed)?;
        match resp.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Err(AppError::NotFound),
            status => {
                tracing::warn!(%status, "letterboxd answered with an error");
                return Err(AppError::Upstream("Letterboxd gibt das Tagebuch gerade nicht heraus. Ist das Profil öffentlich?".into()));
            }
        }
        let mut body = vec![];
        while let Some(part) = resp.chunk().await.map_err(failed)? {
            body.extend_from_slice(&part);
            if body.len() > MAX_FEED {
                return Err(unreadable("feed too large"));
            }
        }
        parse(&String::from_utf8_lossy(&body))
    }
}

fn unreadable(reason: &str) -> AppError {
    tracing::warn!(reason, "letterboxd feed not readable");
    AppError::Upstream("Die Antwort von Letterboxd lässt sich nicht lesen.".into())
}

fn parse(xml: &str) -> AppResult<Feed> {
    let doc = Document::parse(xml).map_err(|err| unreadable(&err.to_string()))?;
    if !doc.root_element().has_tag_name("rss") {
        return Err(unreadable("no rss element"));
    }
    let mut items: Vec<Item> = doc.descendants().filter(|n| n.has_tag_name("item")).filter_map(item).collect();
    items.sort_by(|a, b| (&a.date, a.entry).cmp(&(&b.date, b.entry)));
    let title = doc.descendants().find(|n| n.has_tag_name("channel")).and_then(|c| c.children().find(|n| n.has_tag_name("title"))).and_then(|n| n.text());
    let name = title.and_then(|t| t.trim().strip_prefix("Letterboxd - ")).map(str::trim).filter(|n| !n.is_empty()).map(Into::into);
    Ok(Feed { name, items })
}

/// Listen stehen im selben Feed, haben aber kein Sehdatum und fallen weg.
fn item(node: Node) -> Option<Item> {
    let text = |name: &str| node.children().find(|n| n.tag_name().name() == name).and_then(|n| n.text()).map(str::trim);
    let guid = text("guid")?;
    let date = date(text("watchedDate")?)?;
    // Mit einer Kritik heißt der Eintrag „review“ statt „watch“.
    let entry = guid.strip_prefix("letterboxd-watch-").or_else(|| guid.strip_prefix("letterboxd-review-"))?.parse().ok()?;
    let number = |name: &str| text(name).and_then(|id| id.parse().ok());
    // Einige Miniserien führt Letterboxd auch, bei TMDB sind es Serien.
    let found = number("movieId").map(|id| (Kind::Film, id)).or_else(|| number("tvId").map(|id| (Kind::Serie, id)));
    let Some((kind, tmdb_id)) = found else {
        tracing::warn!(entry, "letterboxd entry without tmdb id skipped");
        return None;
    };
    let rating = text("memberRating").and_then(|r| r.parse::<f64>().ok()).map(|r| (r * 2.0).round() as i64).filter(|r| (1..=10).contains(r));
    let title = text("filmTitle").unwrap_or("Ohne Titel").to_string();
    Some(Item { entry, kind, tmdb_id, date, rating, title, year: number("filmYear") })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Aufbau wie im echten Feed vom Dezember 2026.
    const FEED: &str = r#"<?xml version='1.0' encoding='utf-8'?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:letterboxd="https://letterboxd.com" xmlns:tmdb="https://themoviedb.org">
<channel><title>Letterboxd - Test</title><atom:link rel="self" href="https://letterboxd.com/test/rss/" type="application/rss+xml"/>
<item> <title>Deadpool &amp; Wolverine, 2024 - ★★★½</title> <guid isPermaLink="false">letterboxd-watch-30</guid> <letterboxd:watchedDate>2026-12-19</letterboxd:watchedDate> <letterboxd:rewatch>No</letterboxd:rewatch> <letterboxd:filmTitle>Deadpool &amp; Wolverine</letterboxd:filmTitle> <letterboxd:filmYear>2024</letterboxd:filmYear> <letterboxd:memberRating>3.5</letterboxd:memberRating> <tmdb:movieId>533535</tmdb:movieId> <description><![CDATA[ <p><img src="https://a.ltrbxd.com/x.jpg"/></p> ]]></description> </item>
<item> <title>Heat, 1995</title> <guid isPermaLink="false">letterboxd-review-20</guid> <letterboxd:watchedDate>2026-12-18</letterboxd:watchedDate> <tmdb:movieId>949</tmdb:movieId> </item>
<item> <title>Chernobyl, 2019</title> <guid isPermaLink="false">letterboxd-watch-40</guid> <letterboxd:watchedDate>2026-12-18</letterboxd:watchedDate> <letterboxd:memberRating>5.0</letterboxd:memberRating> <tmdb:tvId>87108</tmdb:tvId> </item>
<item> <title>Ohne Nummer</title> <guid isPermaLink="false">letterboxd-watch-41</guid> <letterboxd:watchedDate>2026-12-18</letterboxd:watchedDate> </item>
<item> <title>Meine Liste</title> <guid isPermaLink="false">letterboxd-list-9</guid> <description><![CDATA[ <ul></ul> ]]></description> </item>
</channel></rss>"#;

    #[test]
    fn feed_wird_gelesen_aelteste_zuerst() {
        let item = |entry, kind, tmdb_id, date: &str, rating, title: &str, year| Item { entry, kind, tmdb_id, date: date.into(), rating, title: title.into(), year };
        let feed = parse(FEED).unwrap();
        assert_eq!(feed.name.as_deref(), Some("Test"));
        assert_eq!(
            feed.items,
            [
                item(20, Kind::Film, 949, "2026-12-18", None, "Ohne Titel", None),
                item(40, Kind::Serie, 87108, "2026-12-18", Some(10), "Ohne Titel", None),
                item(30, Kind::Film, 533535, "2026-12-19", Some(7), "Deadpool & Wolverine", Some(2024)),
            ]
        );
        for broken in ["", "<html></html>", "<rss><channel>"] {
            assert!(parse(broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn name_geht_auch_als_adresse_aber_nichts_anderes() {
        for input in ["Dave_1", " @dave_1 ", "https://letterboxd.com/dave_1/", "www.letterboxd.com/dave_1/films/diary/"] {
            assert_eq!(username(input).as_deref(), Some("dave_1"), "{input}");
        }
        for input in ["", "@", "a b", "..", "https://boese.example/dave", "dave?x=1", "dävid"] {
            assert_eq!(username(input), None, "{input}");
        }
    }
}
