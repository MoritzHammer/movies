//! Liest die Dateien von IMDb und Letterboxd in eine gemeinsame Form.

use std::{
    collections::{HashMap, HashSet},
    io::{Cursor, Read},
};

use bauhaus_kit::{AppError, AppResult};
use serde::Serialize;

/// Schutz vor ZIP-Dateien, die ausgepackt riesig werden.
const MAX_FILE: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Imdb,
    Letterboxd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// Sichtung an einem bestimmten Tag.
    Viewing,
    /// Nur als gesehen oder bewertet markiert. Das Datum ist der Tag der Bewertung.
    Marked,
    Watchlist,
}

/// So nennt die Datei den Titel.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Name {
    #[serde(skip)]
    pub imdb_id: Option<String>,
    pub name: String,
    pub year: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub what: What,
    pub name: Name,
    pub date: String,
    pub rating: Option<i64>,
    pub key: String,
}

#[derive(Debug)]
pub struct Parsed {
    pub source: Source,
    pub rows: Vec<Row>,
    /// Einzelne Folgen, Spiele und Zeilen ohne lesbares Datum.
    pub skipped: usize,
}

type Record = HashMap<String, String>;

pub fn parse(bytes: &[u8]) -> AppResult<Parsed> {
    let parsed = if bytes.starts_with(b"PK") { letterboxd(bytes)? } else { imdb(&text(bytes))? };
    if parsed.rows.is_empty() {
        return Err(AppError::bad("In der Datei steht nichts, was sich importieren lässt."));
    }
    Ok(parsed)
}

/// UTF-8, bei alten IMDb-Dateien Latin-1.
fn text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// Zeilen als Spaltenname (klein) und Wert, damit Reihenfolge und neue Spalten egal sind.
fn records(text: &str) -> AppResult<Vec<Record>> {
    let broken = |_| AppError::bad("Die Datei lässt sich nicht als CSV lesen.");
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(text.as_bytes());
    let head: Vec<String> = reader.headers().map_err(broken)?.iter().map(|h| h.trim().to_lowercase()).collect();
    reader.records().map(|r| Ok(head.iter().cloned().zip(r.map_err(broken)?.iter().map(|v| v.trim().to_string())).collect())).collect()
}

fn get<'a>(record: &'a Record, column: &str) -> &'a str {
    record.get(column).map_or("", String::as_str)
}

/// Nur JJJJ-MM-TT, wie beide Dienste es schreiben.
pub fn date(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.get(..10)?.split('-').collect();
    let [y, m, d] = parts[..] else { return None };
    let number = |s: &str, len: usize| if s.len() == len { s.parse::<u32>().ok() } else { None };
    let (y, m, d) = (number(y, 4)?, number(m, 2)?, number(d, 2)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    ((1..=days).contains(&d) && y >= 1900).then(|| value[..10].to_string())
}

fn imdb(text: &str) -> AppResult<Parsed> {
    let head = text.lines().next().unwrap_or("").to_lowercase();
    if !["const", "your rating", "date rated"].iter().all(|c| head.contains(c)) || head.contains("position") {
        return Err(AppError::bad("Das ist weder das ZIP von Letterboxd noch die CSV mit deinen Bewertungen von IMDb."));
    }
    let (mut rows, mut skipped) = (vec![], 0);
    for r in records(text)? {
        let kind: String = get(&r, "title type").to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        let other = ["tvepisode", "videogame", "musicvideo", "podcastseries", "podcastepisode"].contains(&kind.as_str());
        let rating = get(&r, "your rating").parse().ok().filter(|r| (1..=10).contains(r));
        let id = get(&r, "const");
        match (date(get(&r, "date rated")), rating) {
            (Some(date), Some(rating)) if !other && id.starts_with("tt") => rows.push(Row {
                what: What::Marked,
                name: Name { imdb_id: Some(id.into()), name: get(&r, "title").into(), year: get(&r, "year").parse().ok() },
                date,
                rating: Some(rating),
                key: format!("imdb:{id}"),
            }),
            _ => skipped += 1,
        }
    }
    Ok(Parsed { source: Source::Imdb, rows, skipped })
}

fn letterboxd(bytes: &[u8]) -> AppResult<Parsed> {
    let broken = || AppError::bad("Die ZIP-Datei lässt sich nicht lesen.");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| broken())?;
    let mut files: HashMap<String, Vec<Record>> = HashMap::new();
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|_| broken())?;
        let path = file.name().map_err(|_| broken())?.to_string();
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        // Gelöschtes und Verwaistes liegt unter gleichem Namen in eigenen Ordnern.
        let own = !folder.split('/').any(|f| ["deleted", "orphaned", "likes", "lists", "__MACOSX"].contains(&f));
        if own && ["diary.csv", "ratings.csv", "watched.csv", "watchlist.csv"].contains(&name) {
            let mut content = vec![];
            file.take(MAX_FILE + 1).read_to_end(&mut content).map_err(|_| broken())?;
            if content.len() as u64 > MAX_FILE {
                return Err(AppError::bad("Die ZIP-Datei ist ausgepackt zu groß."));
            }
            files.insert(name.to_string(), records(&text(&content))?);
        }
    }
    if files.is_empty() {
        return Err(AppError::bad("In der ZIP-Datei fehlt der Export von Letterboxd."));
    }

    let mut skipped = 0;
    let mut read = |file: &str, what: What, day: &str| -> Vec<Row> {
        let all = files.remove(file).unwrap_or_default();
        let count = all.len();
        let rows: Vec<Row> = all.iter().filter_map(|r| letterboxd_row(r, what, day)).collect();
        skipped += count - rows.len();
        rows
    };
    let mut rows = read("diary.csv", What::Viewing, "watched date");
    let ratings = read("ratings.csv", What::Marked, "date");
    let watched = read("watched.csv", What::Marked, "date");
    let watchlist = read("watchlist.csv", What::Watchlist, "date");

    // ratings.csv nennt auch Filme aus dem Tagebuch, watched.csv alle. Jeder Film zählt nur einmal.
    let mut known: HashSet<Name> = rows.iter().map(|r| r.name.clone()).collect();
    for row in ratings {
        if known.insert(row.name.clone()) {
            rows.push(row);
        } else if let Some(last) = unrated(&mut rows, &row.name) {
            last.rating = row.rating;
        }
    }
    rows.extend(watched.into_iter().filter(|r| known.insert(r.name.clone())));
    rows.extend(watchlist);
    Ok(Parsed { source: Source::Letterboxd, rows, skipped })
}

/// Neuester Eintrag eines Films, wenn keiner seiner Einträge eine Bewertung hat.
fn unrated<'a>(rows: &'a mut [Row], name: &Name) -> Option<&'a mut Row> {
    if rows.iter().any(|r| r.name == *name && r.rating.is_some()) {
        return None;
    }
    rows.iter_mut().filter(|r| r.name == *name && r.what == What::Viewing).max_by(|a, b| a.date.cmp(&b.date))
}

fn letterboxd_row(r: &Record, what: What, day: &str) -> Option<Row> {
    let name = get(r, "name");
    let date = date(get(r, day)).or_else(|| date(get(r, "date")))?;
    if name.is_empty() {
        return None;
    }
    let uri = get(r, "letterboxd uri");
    let year = get(r, "year").parse().ok();
    let id = if uri.is_empty() { format!("{name} {}", year.unwrap_or(0)) } else { uri.into() };
    Some(Row {
        what,
        // Halbe Sterne von 0,5 bis 5 werden zu 1 bis 10.
        rating: get(r, "rating").parse::<f64>().ok().map(|v| (v * 2.0).round() as i64).filter(|v| (1..=10).contains(v)),
        key: if what == What::Viewing { format!("letterboxd:{id}:{date}") } else { format!("letterboxd:{id}") },
        name: Name { imdb_id: None, name: name.into(), year },
        date,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::zip_file;

    #[test]
    fn imdb_liest_bewertungen_und_laesst_folgen_weg() {
        let csv = "\u{feff}Const,Your Rating,Date Rated,Title,Original Title,URL,Title Type,IMDb Rating,Year\r\n\
            tt0113277,9,2020-05-01,\"Heat, der Film\",Heat,https://x,Movie,8.3,1995\r\n\
            tt0903747,10,2021-01-01,Breaking Bad,Breaking Bad,https://x,TV Series,9.5,2008\r\n\
            tt0959621,8,2021-01-01,Pilot,Pilot,https://x,TV Episode,9.0,2008\r\n\
            tt0959622,8,2021-01-01,Pilot,Pilot,https://x,tvEpisode,9.0,2008\r\n\
            tt1,8,2021-02-30,Kaputt,Kaputt,https://x,Movie,9.0,2008\r\n";
        let parsed = parse(csv.as_bytes()).unwrap();
        assert_eq!((parsed.source, parsed.rows.len(), parsed.skipped), (Source::Imdb, 2, 3));
        assert_eq!((parsed.rows[0].name.name.as_str(), parsed.rows[0].rating, parsed.rows[0].date.as_str()), ("Heat, der Film", Some(9), "2020-05-01"));
    }

    #[test]
    fn letterboxd_zaehlt_jeden_film_einmal() {
        let zip = zip_file(&[
            ("diary.csv", "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n2025-03-02,Heat,1995,https://boxd.it/a,,,,2025-03-01\n2025-06-02,Heat,1995,https://boxd.it/b,,Yes,,2025-06-01\n"),
            ("ratings.csv", "Date,Name,Year,Letterboxd URI,Rating\n2025-03-02,Heat,1995,https://boxd.it/h,4.5\n2025-03-03,Alien,1979,https://boxd.it/c,0.5\n"),
            ("watched.csv", "Date,Name,Year,Letterboxd URI\n2025-03-02,Heat,1995,https://boxd.it/h\n2025-03-03,Alien,1979,https://boxd.it/c\n2025-03-04,\"Me, Myself\",2000,https://boxd.it/d\n"),
            ("watchlist.csv", "Date,Name,Year,Letterboxd URI\n2025-03-05,Dune,2021,https://boxd.it/e\n"),
            ("deleted/diary.csv", "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n2025-03-02,Weg,1995,https://boxd.it/z,,,,2025-03-01\n"),
        ]);
        let rows = parse(&zip).unwrap().rows;
        let short: Vec<_> = rows.iter().map(|r| (r.name.name.as_str(), r.date.as_str(), r.rating, r.what)).collect();
        assert_eq!(
            short,
            [
                ("Heat", "2025-03-01", None, What::Viewing),
                ("Heat", "2025-06-01", Some(9), What::Viewing),
                ("Alien", "2025-03-03", Some(1), What::Marked),
                ("Me, Myself", "2025-03-04", None, What::Marked),
                ("Dune", "2025-03-05", None, What::Watchlist),
            ]
        );
    }

    #[test]
    fn falsche_dateien_werden_erklaert() {
        for (bytes, expected) in [
            (&b"Hallo"[..], "weder"),
            (b"PK kaputt", "nicht lesen"),
            (b"Position,Const,Your Rating,Date Rated\n1,tt1,5,2020-01-01\n", "weder"),
            (b"Const,Your Rating,Date Rated,Title\n", "nichts"),
        ] {
            assert!(parse(bytes).unwrap_err().to_string().contains(expected));
        }
        assert!(parse(&zip_file(&[("foo.txt", "x")])).unwrap_err().to_string().contains("fehlt"));
    }
}
