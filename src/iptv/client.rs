//! Einziger Weg zum IPTV-Anbieter (Xtream). Holt nur Titellisten, nie einen Stream.
//! Zugangsdaten stehen in der Adresse jeder Anfrage. Deshalb kommt keine Adresse in eine Meldung oder ins Protokoll.

use std::{
    fmt,
    io::{self, Read},
    time::Duration,
};

use bauhaus_kit::{config::var, AppError, AppResult};
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{
    de::{IgnoredAny, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer,
};
use serde_json::Value;
use tokio::sync::mpsc;

use super::names;
use crate::tmdb::Kind;

/// Mehr hat kein Anbieter. Schützt den Speicher, falls eine Antwort nie endet.
const MAX_TITLES: usize = 500_000;

pub struct Xtream {
    http: Client,
    base: String,
    username: String,
    password: String,
}

/// Eine Lesart eines Titels: vereinfachter Name, Jahr und TMDB-Nummer, 0 heißt unbekannt.
pub type Row = (String, i64, i64);

pub struct List {
    pub count: usize,
    pub rows: Vec<Row>,
}

impl Xtream {
    /// Ohne alle drei Angaben gibt es kein IPTV.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        let (Some(base), Some(username), Some(password)) = (var("XTREAM_URL"), var("XTREAM_USERNAME"), var("XTREAM_PASSWORD")) else { return Ok(None) };
        Self::new(&base, username, password).map(Some)
    }

    pub fn new(base: &str, username: String, password: String) -> anyhow::Result<Self> {
        // Keine Weiterleitung, sonst gingen die Zugangsdaten an einen fremden Server.
        let http = Client::builder().connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(300)).redirect(Policy::none()).user_agent("movies").build()?;
        Ok(Self { http, base: base.trim_end_matches('/').to_string(), username, password })
    }

    /// Alle Filme oder Serien. Die Liste kann viele Megabyte haben und wird deshalb gelesen, während sie ankommt.
    pub async fn list(&self, kind: Kind) -> AppResult<List> {
        let action = if kind == Kind::Film { "get_vod_streams" } else { "get_series" };
        let query = [("username", self.username.as_str()), ("password", &self.password), ("action", action)];
        let mut resp = self.http.get(format!("{}/player_api.php", self.base)).query(&query).send().await.map_err(unreachable)?;
        match resp.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(refused()),
            status => {
                tracing::warn!(%status, "iptv answered with an error");
                return Err(AppError::Upstream("Der IPTV-Anbieter antwortet mit einem Fehler.".into()));
            }
        }
        let (send, chunks) = mpsc::channel(4);
        let reading = tokio::task::spawn_blocking(move || read(Body { chunks, current: vec![], at: 0 }));
        while let Some(chunk) = resp.chunk().await.map_err(unreachable)? {
            if send.send(chunk.to_vec()).await.is_err() {
                break; // Der Leser hat aufgegeben und sagt gleich, warum.
            }
        }
        drop(send);
        reading.await?
    }
}

fn unreachable(err: reqwest::Error) -> AppError {
    tracing::warn!(error = ?err.without_url(), "iptv request failed");
    AppError::Upstream("Der IPTV-Anbieter ist gerade nicht erreichbar.".into())
}

fn refused() -> AppError {
    AppError::Upstream("Der IPTV-Anbieter nimmt die Zugangsdaten nicht an. Bitte die Angaben mit XTREAM in der .env prüfen.".into())
}

/// Macht aus den ankommenden Stücken etwas, das sich am Stück lesen lässt.
struct Body {
    chunks: mpsc::Receiver<Vec<u8>>,
    current: Vec<u8>,
    at: usize,
}

impl Read for Body {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.at == self.current.len() {
            match self.chunks.blocking_recv() {
                Some(chunk) => (self.current, self.at) = (chunk, 0),
                None => return Ok(0),
            }
        }
        let count = out.len().min(self.current.len() - self.at);
        out[..count].copy_from_slice(&self.current[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

/// Anbieter schreiben Zahlen mal als Zahl, mal als Text, und lassen weg, was sie nicht haben.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Item {
    name: Value,
    title: Value,
    year: Value,
    release_date: Value,
    #[serde(rename = "releaseDate")]
    release_date_too: Value,
    tmdb: Value,
    tmdb_id: Value,
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

impl Item {
    fn rows(&self) -> Vec<Row> {
        let tmdb_id = [&self.tmdb, &self.tmdb_id].iter().find_map(|v| text(v).parse().ok().filter(|id| *id > 0)).unwrap_or(0);
        let year = [&self.year, &self.release_date, &self.release_date_too].iter().find_map(|v| names::year(&text(v)));
        let readings = [&self.name, &self.title].into_iter().flat_map(|v| names::readings(&text(v)));
        readings.map(|(name, in_name)| (name, year.or(in_name).unwrap_or(0), tmdb_id)).collect()
    }
}

struct Titles;

impl<'de> Visitor<'de> for Titles {
    type Value = Option<List>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("eine Liste von Titeln")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut list = List { count: 0, rows: vec![] };
        while let Some(item) = seq.next_element::<Item>()? {
            list.count += 1;
            if list.count > MAX_TITLES {
                return Err(serde::de::Error::custom("too many titles"));
            }
            list.rows.extend(item.rows());
        }
        Ok(Some(list))
    }

    /// Statt der Liste die Angaben zum Konto: So antwortet Xtream auf falsche Zugangsdaten.
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(None)
    }
}

fn read(body: Body) -> AppResult<List> {
    match serde_json::Deserializer::from_reader(io::BufReader::new(body)).deserialize_any(Titles) {
        Ok(Some(list)) => Ok(list),
        Ok(None) => Err(refused()),
        Err(err) => {
            // Nur Art und Stelle: Der Text des Fehlers könnte aus der Antwort zitieren.
            tracing::warn!(kind = ?err.classify(), line = err.line(), column = err.column(), "iptv list unreadable");
            Err(AppError::Upstream("Die Liste des IPTV-Anbieters lässt sich nicht lesen.".into()))
        }
    }
}
