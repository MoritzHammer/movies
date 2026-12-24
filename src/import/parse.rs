//! Liest die Dateien von IMDb und Letterboxd in eine gemeinsame Form.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    io::{Cursor, Read},
};

use bauhaus_kit::{AppError, AppResult};
use serde::Serialize;

use crate::diary::MAX_NOTE;

/// Schutz vor ZIP-Dateien, die ausgepackt riesig werden.
const MAX_FILE: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Imdb,
    Letterboxd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    pub source: Source,
    pub what: What,
    pub name: Name,
    pub date: String,
    pub rating: Option<i64>,
    /// Kritik bei Letterboxd.
    pub note: Option<String>,
    pub key: String,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub rows: Vec<Row>,
    /// Einzelne Folgen, Spiele und Zeilen ohne lesbares Datum.
    pub skipped: usize,
    /// Dateien, für die es in Movies nichts Passendes gibt.
    pub ignored: BTreeSet<&'static str>,
}

/// Eine hochgeladene Datei. Der Name zählt nur, wo der Inhalt nicht reicht.
pub struct File<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
}

type Record = HashMap<String, String>;
/// Zeilen von Letterboxd nach Art, egal ob aus dem ZIP oder einzeln.
type Tables = HashMap<Table, Vec<Record>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Table {
    Diary,
    Ratings,
    Watched,
    Watchlist,
    Reviews,
}

pub fn parse(files: &[File]) -> AppResult<Parsed> {
    let mut parsed = Parsed::default();
    let mut tables = Tables::new();
    for file in files {
        if file.bytes.starts_with(b"PK") {
            unzip(file.bytes, &mut tables, &mut parsed)?;
        } else {
            single(file, &mut tables, &mut parsed)?;
        }
    }
    letterboxd(tables, &mut parsed);
    // Dieselbe Zeile aus zwei Dateien, etwa aus dem ZIP und noch einmal einzeln.
    let mut seen = HashSet::new();
    parsed.rows.retain(|r| seen.insert((r.what, r.key.clone())));
    if parsed.rows.is_empty() {
        let what = if files.len() == 1 { "In der Datei steht nichts, was sich importieren lässt." } else { "In den Dateien steht nichts, was sich importieren lässt." };
        return Err(if parsed.ignored.is_empty() {
            AppError::bad(what)
        } else {
            let ignored: Vec<&str> = parsed.ignored.iter().copied().collect();
            AppError::bad(format!("{what} Dafür gibt es in Movies keinen Platz: {}.", ignored.join(", ")))
        });
    }
    Ok(parsed)
}

/// Erkennt eine einzelne CSV an ihren Spalten.
fn single(file: &File, tables: &mut Tables, parsed: &mut Parsed) -> AppResult<()> {
    let text = text(file.bytes);
    let head: HashSet<String> = columns(&text)?.into_iter().collect();
    let has = |column: &str| head.contains(column);
    let name = file.name.to_lowercase();
    if has("const") && (has("position") || (has("your rating") && has("date rated"))) {
        return imdb(&text, parsed);
    }
    let table = if has("letterboxd uri") && has("name") {
        if has("review") {
            Table::Reviews
        } else if has("watched date") {
            Table::Diary
        } else if has("rating") {
            Table::Ratings
        // Diese drei haben dieselben Spalten.
        } else if name.contains("watchlist") {
            Table::Watchlist
        } else if name.contains("watched") {
            Table::Watched
        } else if name.contains("films") {
            parsed.ignored.insert("Likes");
            return Ok(());
        } else {
            return Err(AppError::bad(format!("Ist „{}“ deine Watchlist oder die Liste der gesehenen Filme? Nenne die Datei wieder „watchlist.csv“ oder „watched.csv“.", file.name)));
        }
    } else {
        let ignored = if has("date joined") {
            "Profil"
        } else if has("comment") {
            "Kommentare"
        } else if text.to_lowercase().starts_with("letterboxd list export") {
            "Listen"
        } else if has("letterboxd uri") {
            "Likes"
        } else {
            let name = if file.name.is_empty() { "Die Datei".to_string() } else { format!("„{}“", file.name) };
            return Err(AppError::bad(format!("{name} ist weder ein Export von Letterboxd noch von IMDb.")));
        };
        parsed.ignored.insert(ignored);
        return Ok(());
    };
    tables.entry(table).or_default().extend(records(&text)?);
    Ok(())
}

/// UTF-8, bei alten IMDb-Dateien Latin-1.
fn text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn broken_csv(_: csv::Error) -> AppError {
    AppError::bad("Die Datei lässt sich nicht als CSV lesen.")
}

fn reader(text: &str) -> csv::Reader<&[u8]> {
    csv::ReaderBuilder::new().flexible(true).from_reader(text.as_bytes())
}

fn columns(text: &str) -> AppResult<Vec<String>> {
    Ok(reader(text).headers().map_err(broken_csv)?.iter().map(|h| h.trim().to_lowercase()).collect())
}

/// Zeilen als Spaltenname (klein) und Wert, damit Reihenfolge und neue Spalten egal sind.
fn records(text: &str) -> AppResult<Vec<Record>> {
    let head = columns(text)?;
    reader(text).records().map(|r| Ok(head.iter().cloned().zip(r.map_err(broken_csv)?.iter().map(|v| v.trim().to_string())).collect())).collect()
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

/// Bewertungen und Watchlist. Steht auf der Watchlist schon eine eigene Bewertung, ist der Titel gesehen.
fn imdb(text: &str, parsed: &mut Parsed) -> AppResult<()> {
    for r in records(text)? {
        let kind: String = get(&r, "title type").to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        let other = ["tvepisode", "videogame", "musicvideo", "podcastseries", "podcastepisode"].contains(&kind.as_str());
        let rating = get(&r, "your rating").parse().ok().filter(|r| (1..=10).contains(r));
        let id = get(&r, "const");
        let rated = rating.and(date(get(&r, "date rated"))).map(|date| (What::Marked, date));
        let listed = || date(get(&r, "created")).filter(|_| r.contains_key("position")).map(|date| (What::Watchlist, date));
        match rated.or_else(listed) {
            Some((what, date)) if !other && id.starts_with("tt") => parsed.rows.push(Row {
                source: Source::Imdb,
                what,
                name: Name { imdb_id: Some(id.into()), name: get(&r, "title").into(), year: get(&r, "year").parse().ok() },
                date,
                rating: rating.filter(|_| what == What::Marked),
                note: None,
                key: format!("imdb:{id}"),
            }),
            _ => parsed.skipped += 1,
        }
    }
    Ok(())
}

fn unzip(bytes: &[u8], tables: &mut Tables, parsed: &mut Parsed) -> AppResult<()> {
    let broken = || AppError::bad("Die ZIP-Datei lässt sich nicht lesen.");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| broken())?;
    let mut found = false;
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|_| broken())?;
        let path = file.name().map_err(|_| broken())?.to_string();
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let inside = |name: &str| folder.split('/').any(|f| f == name);
        if inside("__MACOSX") || !name.ends_with(".csv") {
            continue;
        }
        // Gelöschtes und Verwaistes liegt unter gleichem Namen in eigenen Ordnern.
        let folders = [("deleted", "Gelöschtes"), ("orphaned", "verwaiste Einträge"), ("likes", "Likes"), ("lists", "Listen")];
        let table = match (folders.iter().find(|(f, _)| inside(f)), name) {
            (Some((_, label)), _) => Err(*label),
            (None, "diary.csv") => Ok(Table::Diary),
            (None, "ratings.csv") => Ok(Table::Ratings),
            (None, "watched.csv") => Ok(Table::Watched),
            (None, "watchlist.csv") => Ok(Table::Watchlist),
            (None, "reviews.csv") => Ok(Table::Reviews),
            (None, "comments.csv") => Err("Kommentare"),
            (None, "profile.csv") => Err("Profil"),
            _ => continue,
        };
        let mut content = vec![];
        file.take(MAX_FILE + 1).read_to_end(&mut content).map_err(|_| broken())?;
        if content.len() as u64 > MAX_FILE {
            return Err(AppError::bad("Die ZIP-Datei ist ausgepackt zu groß."));
        }
        let text = text(&content);
        match table {
            Ok(table) => {
                found = true;
                tables.entry(table).or_default().extend(records(&text)?);
            }
            // Letterboxd legt auch leere Dateien an, die braucht niemand zu wissen.
            Err(label) if text.trim().lines().count() > 1 => { parsed.ignored.insert(label); }
            Err(_) => {}
        }
    }
    if found { Ok(()) } else { Err(AppError::bad("In der ZIP-Datei fehlt der Export von Letterboxd.")) }
}

fn letterboxd(mut tables: Tables, parsed: &mut Parsed) {
    let mut read = |table: Table, what: What, day: &str| -> Vec<Row> {
        let all = tables.remove(&table).unwrap_or_default();
        let rows: Vec<Row> = all.iter().filter_map(|r| letterboxd_row(r, what, day)).collect();
        parsed.skipped += all.len() - rows.len();
        rows
    };
    let mut rows = read(Table::Diary, What::Viewing, "watched date");
    let reviews = read(Table::Reviews, What::Viewing, "watched date");
    let ratings = read(Table::Ratings, What::Marked, "date");
    let watched = read(Table::Watched, What::Marked, "date");
    let watchlist = read(Table::Watchlist, What::Watchlist, "date");

    // Eine Kritik mit Sehtag gehört zum selben Eintrag im Tagebuch, ohne Sehtag nur zum Film.
    let (dated, undated): (Vec<Row>, Vec<Row>) = reviews.into_iter().partition(|r| r.what == What::Viewing);
    for review in dated {
        let same = rows.iter().position(|r| r.key == review.key).or_else(|| rows.iter().position(|r| r.name == review.name && r.date == review.date && r.note.is_none()));
        match same {
            Some(i) => {
                rows[i].note = review.note;
                rows[i].rating = rows[i].rating.or(review.rating);
            }
            None => rows.push(review),
        }
    }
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
    for review in undated {
        if known.insert(review.name.clone()) {
            rows.push(review);
            continue;
        }
        if let Some(last) = unrated(&mut rows, &review.name) {
            last.rating = review.rating;
        }
        match rows.iter_mut().filter(|r| r.name == review.name && r.note.is_none()).max_by(|a, b| a.date.cmp(&b.date)) {
            Some(last) => last.note = review.note,
            None => parsed.skipped += 1,
        }
    }
    rows.extend(watchlist);
    parsed.rows.extend(rows);
}

/// Neuester Eintrag eines Films, wenn keiner seiner Einträge eine Bewertung hat.
fn unrated<'a>(rows: &'a mut [Row], name: &Name) -> Option<&'a mut Row> {
    if rows.iter().any(|r| r.name == *name && r.rating.is_some()) {
        return None;
    }
    rows.iter_mut().filter(|r| r.name == *name).max_by(|a, b| a.date.cmp(&b.date))
}

fn letterboxd_row(r: &Record, what: What, day: &str) -> Option<Row> {
    let name = get(r, "name");
    let watched = date(get(r, day));
    let note = note(get(r, "review"));
    // Nur Kritiken gibt es auch ohne Sehtag.
    let what = if what == What::Viewing && watched.is_none() && note.is_some() { What::Marked } else { what };
    let date = watched.or_else(|| date(get(r, "date")))?;
    if name.is_empty() {
        return None;
    }
    let uri = get(r, "letterboxd uri");
    let year = get(r, "year").parse().ok();
    let id = if uri.is_empty() { format!("{name} {}", year.unwrap_or(0)) } else { uri.into() };
    Some(Row {
        source: Source::Letterboxd,
        what,
        // Halbe Sterne von 0,5 bis 5 werden zu 1 bis 10.
        rating: get(r, "rating").parse::<f64>().ok().map(|v| (v * 2.0).round() as i64).filter(|v| (1..=10).contains(v)),
        note,
        key: if what == What::Viewing { format!("letterboxd:{id}:{date}") } else { format!("letterboxd:{id}") },
        name: Name { imdb_id: None, name: name.into(), year },
        date,
    })
}

/// Kritik als Notiz: ohne die HTML-Auszeichnung von Letterboxd und in einer Zeile, wie das Notizfeld.
fn note(review: &str) -> Option<String> {
    const TAGS: [&str; 9] = ["a", "b", "blockquote", "br", "em", "i", "p", "strong", "u"];
    let mut plain = String::new();
    let mut rest = review;
    while let Some(start) = rest.find('<') {
        plain.push_str(&rest[..start]);
        rest = &rest[start..];
        let tag = rest.find('>').map(|end| (&rest[1..end], end));
        let name = |tag: &str| tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("").to_lowercase();
        match tag.map(|(tag, end)| (name(tag), end)) {
            Some((name, end)) if TAGS.contains(&name.as_str()) => {
                if ["br", "p", "blockquote"].contains(&name.as_str()) {
                    plain.push(' ');
                }
                rest = &rest[end + 1..];
            }
            // Ein Kleinerzeichen im Text, etwa „<3“.
            _ => {
                plain.push('<');
                rest = &rest[1..];
            }
        }
    }
    plain.push_str(rest);
    for (code, sign) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#039;", "'"), ("&nbsp;", " "), ("&amp;", "&")] {
        plain = plain.replace(code, sign);
    }
    let words: Vec<&str> = plain.split_whitespace().collect();
    let mut note = words.join(" ");
    if note.chars().count() > MAX_NOTE {
        note = note.chars().take(MAX_NOTE - 1).chain(['…']).collect();
    }
    (!note.is_empty()).then_some(note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::zip_file;

    fn parse_one(name: &str, bytes: impl AsRef<[u8]>) -> AppResult<Parsed> {
        parse(&[File { name, bytes: bytes.as_ref() }])
    }

    #[test]
    fn imdb_liest_bewertungen_und_laesst_folgen_weg() {
        let csv = "\u{feff}Const,Your Rating,Date Rated,Title,Original Title,URL,Title Type,IMDb Rating,Year\r\n\
            tt0113277,9,2020-05-01,\"Heat, der Film\",Heat,https://x,Movie,8.3,1995\r\n\
            tt0903747,10,2021-01-01,Breaking Bad,Breaking Bad,https://x,TV Series,9.5,2008\r\n\
            tt0959621,8,2021-01-01,Pilot,Pilot,https://x,TV Episode,9.0,2008\r\n\
            tt0959622,8,2021-01-01,Pilot,Pilot,https://x,tvEpisode,9.0,2008\r\n\
            tt1,8,2021-02-30,Kaputt,Kaputt,https://x,Movie,9.0,2008\r\n";
        let parsed = parse_one("ratings.csv", csv).unwrap();
        assert_eq!((parsed.rows[0].source, parsed.rows.len(), parsed.skipped), (Source::Imdb, 2, 3));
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
        let rows = parse_one("x.zip", &zip).unwrap().rows;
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

    const FILMS: &str = "Date,Name,Year,Letterboxd URI\n2025-03-05,Dune,2021,https://boxd.it/e\n";

    #[test]
    fn imdb_watchlist_wird_vorgemerkt_und_bewertetes_gilt_als_gesehen() {
        let csv = "Position,Const,Created,Modified,Description,Title,Original Title,URL,Title Type,IMDb Rating,Runtime (mins),Year,Genres,Num Votes,Release Date,Directors,Your Rating,Date Rated\n\
            1,tt0113277,2024-05-01,2024-05-01,,Heat,Heat,https://x,Movie,8.3,170,1995,\"Crime, Drama\",1,1995-12-15,Michael Mann,,\n\
            2,tt0903747,2024-05-02,2024-05-02,,Breaking Bad,Breaking Bad,https://x,TV Series,9.5,45,2008,Crime,1,2008-01-20,,10,2025-01-01\n\
            3,tt0959621,2024-05-03,2024-05-03,,Pilot,Pilot,https://x,TV Episode,9.0,58,2008,Crime,1,2008-01-20,,,\n";
        let parsed = parse_one("WATCHLIST.csv", csv).unwrap();
        let short: Vec<_> = parsed.rows.iter().map(|r| (r.name.name.as_str(), r.what, r.date.as_str(), r.rating)).collect();
        assert_eq!(short, [("Heat", What::Watchlist, "2024-05-01", None), ("Breaking Bad", What::Marked, "2025-01-01", Some(10))]);
        assert_eq!(parsed.skipped, 1);
    }

    #[test]
    fn einzelne_dateien_werden_erkannt() {
        for (name, csv, what) in [
            ("a.csv", "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n2025-03-02,Heat,1995,https://boxd.it/a,,,,2025-03-01\n", What::Viewing),
            ("b.csv", "Date,Name,Year,Letterboxd URI,Rating\n2025-03-02,Heat,1995,https://boxd.it/h,4.5\n", What::Marked),
            ("c.csv", "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Review,Tags,Watched Date\n2025-03-02,Heat,1995,https://boxd.it/a,,,Gut,,2025-03-01\n", What::Viewing),
            ("watched (1).csv", FILMS, What::Marked),
            ("watchlist 2.csv", FILMS, What::Watchlist),
        ] {
            assert_eq!(parse_one(name, csv).unwrap().rows[0].what, what, "{name}");
        }
        assert!(parse_one("x.csv", FILMS).unwrap_err().to_string().contains("Watchlist oder"));
    }

    #[test]
    fn mehrere_dateien_zusammen_und_unpassendes_wird_genannt() {
        let files = [
            ("watchlist.csv", FILMS),
            ("films.csv", FILMS),
            ("comments.csv", "Date,Content,Comment\n2025-01-01,https://boxd.it/x,Hallo\n"),
            ("profile.csv", "Date Joined,Username\n2025-01-01,test\n"),
            ("ratings.csv", "Const,Your Rating,Date Rated,Title\ntt0113277,9,2020-05-01,Heat\n"),
        ];
        let parsed = parse(&files.map(|(name, csv)| File { name, bytes: csv.as_bytes() })).unwrap();
        assert_eq!(parsed.rows.iter().map(|r| r.source).collect::<Vec<_>>(), [Source::Imdb, Source::Letterboxd]);
        assert_eq!(parsed.ignored.iter().copied().collect::<Vec<_>>(), ["Kommentare", "Likes", "Profil"]);
        let err = parse_one("comments.csv", files[2].1).unwrap_err().to_string();
        assert!(err.contains("Kommentare"), "{err}");

        let zip = zip_file(&[("export/watchlist.csv", FILMS), ("export/likes/films.csv", FILMS), ("export/deleted/diary.csv", "Date,Name\n"), ("__MACOSX/export/._diary.csv", "x\ny\n")]);
        // Dieselbe Datei im ZIP und einzeln zählt einmal.
        let parsed = parse(&[File { name: "x.zip", bytes: &zip }, File { name: "watchlist.csv", bytes: FILMS.as_bytes() }]).unwrap();
        assert_eq!((parsed.rows.len(), parsed.ignored.into_iter().collect::<Vec<_>>()), (1, vec!["Likes"]));
    }

    #[test]
    fn kritiken_werden_zur_notiz() {
        let zip = zip_file(&[
            ("diary.csv", "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n2025-03-02,Heat,1995,https://boxd.it/a,4,,,2025-03-01\n"),
            ("ratings.csv", "Date,Name,Year,Letterboxd URI,Rating\n2025-03-03,Alien,1979,https://boxd.it/c,0.5\n"),
            ("reviews.csv", "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Review,Tags,Watched Date\n\
                2025-03-02,Heat,1995,https://boxd.it/a,4,,\"<i>Kaffee</i> &amp; Waffen <3\n\nGut.\",,2025-03-01\n\
                2025-04-02,Alien,1979,https://boxd.it/k,0.5,,Dunkel,,\n\
                2025-04-03,Dune,2021,https://boxd.it/m,3,,Sand,,2025-04-01\n"),
        ]);
        let rows = parse_one("x.zip", zip).unwrap().rows;
        let short: Vec<_> = rows.iter().map(|r| (r.name.name.as_str(), r.what, r.rating, r.note.as_deref())).collect();
        assert_eq!(
            short,
            [
                ("Heat", What::Viewing, Some(8), Some("Kaffee & Waffen <3 Gut.")),
                ("Dune", What::Viewing, Some(6), Some("Sand")),
                ("Alien", What::Marked, Some(1), Some("Dunkel")),
            ]
        );
        assert_eq!(note(&"ä".repeat(MAX_NOTE + 5)).unwrap().chars().count(), MAX_NOTE);
        assert_eq!(note(" <br/> "), None);
    }

    #[test]
    fn falsche_dateien_werden_erklaert() {
        for (bytes, expected) in [
            (&b"Hallo"[..], "weder"),
            (b"PK kaputt", "nicht lesen"),
            (b"Name,Year\nHeat,1995\n", "weder"),
            (b"Const,Your Rating,Date Rated,Title\n", "nichts"),
        ] {
            assert!(parse_one("", bytes).unwrap_err().to_string().contains(expected));
        }
        assert!(parse_one("", zip_file(&[("foo.txt", "x")])).unwrap_err().to_string().contains("fehlt"));
    }
}
