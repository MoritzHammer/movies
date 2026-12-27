//! Die festen Bestenlisten. Eine Datei je Liste, mit den Nummern von TMDB. Preise nennen statt eines Platzes das Jahr der Verleihung.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::tmdb::Kind;

#[derive(Deserialize)]
pub struct List {
    pub id: String,
    /// Kurz, für den Knopf.
    pub label: String,
    pub title: String,
    pub source: String,
    pub url: String,
    /// Name des Preises, nur bei Listen von Preisträgern.
    pub award: Option<String>,
    pub entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    #[serde(default = "film")]
    pub kind: Kind,
    pub id: i64,
    /// Gilt nur, solange TMDB den Film noch nicht beschrieben hat.
    pub title: String,
    pub year: Option<i64>,
    pub rank: Option<i64>,
    pub poster: Option<String>,
}

impl Entry {
    pub fn new(id: i64, title: String, year: Option<i64>) -> Self {
        Self { kind: Kind::Film, id, title, year, rank: None, poster: None }
    }
}

fn film() -> Kind {
    Kind::Film
}

const FILES: [&str; 7] = [
    include_str!("lists/kritiker.json"),
    include_str!("lists/regie.json"),
    include_str!("lists/afi.json"),
    include_str!("lists/weltkino.json"),
    include_str!("lists/bbc-21.json"),
    include_str!("lists/oscar.json"),
    include_str!("lists/palme.json"),
];

pub static LISTS: LazyLock<Vec<List>> = LazyLock::new(|| FILES.iter().map(|file| serde_json::from_str(file).expect("Bestenliste ist gültiges JSON")).collect());

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn listen_sind_vollstaendig_und_ohne_dubletten() {
        assert_eq!(LISTS.iter().map(|l| (l.id.as_str(), l.entries.len())).collect::<Vec<_>>(), [("kritiker", 100), ("regie", 104), ("afi", 100), ("weltkino", 100), ("bbc-21", 102), ("oscar", 98), ("palme", 79)]);
        for list in LISTS.iter() {
            let ids: HashSet<_> = list.entries.iter().map(|e| (e.kind, e.id)).collect();
            assert_eq!(ids.len(), list.entries.len(), "{}", list.id);
            assert!(list.url.starts_with("https://"));
            assert!(list.entries.iter().all(|e| e.id > 0 && !e.title.is_empty() && e.year.is_some() && e.rank.is_some() == list.award.is_none()), "{}", list.id);
        }
    }
}
