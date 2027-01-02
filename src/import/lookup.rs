//! Ordnet Namen aus der Datei einem Titel bei TMDB zu.

use std::{collections::HashMap, sync::Arc};

use bauhaus_kit::{AppError, AppResult};
use tokio::task::JoinSet;

use super::parse::Name;
use crate::{
    titles,
    tmdb::{Kind, Title},
    Movies,
};

/// TMDB verträgt rund 40 Anfragen in der Sekunde.
const PARALLEL: usize = 8;
const MAX_CANDIDATES: usize = 6;

#[derive(Debug, Clone)]
pub enum Match {
    /// Nummer in der eigenen Datenbank.
    Sure(i64),
    Unclear(Vec<Title>),
    Missing,
}

/// Sucht alle Namen. progress bekommt nach jedem Schub die Zahl der fertigen.
pub async fn all(app: &Movies, user_id: i64, names: Vec<Name>, progress: impl Fn(usize)) -> AppResult<HashMap<Name, Match>> {
    let mut found = HashMap::new();
    let mut open = vec![];
    for name in names {
        match known(app, user_id, &name).await? {
            Some(id) => { found.insert(name, Match::Sure(id)); }
            None => open.push(name),
        }
    }
    progress(found.len());
    let app = Arc::new(app.clone());
    for batch in open.chunks(PARALLEL) {
        let mut tasks = JoinSet::new();
        for name in batch.iter().cloned() {
            let app = app.clone();
            tasks.spawn(async move { one(&app, &name).await.map(|m| (name, m)) });
        }
        while let Some(done) = tasks.join_next().await {
            let (name, result) = done??;
            found.insert(name, result);
        }
        progress(found.len());
    }
    Ok(found)
}

/// Schon früher zugeordnet: über die Nummer von IMDb oder eine bestätigte Zuordnung.
async fn known(app: &Movies, user_id: i64, name: &Name) -> AppResult<Option<i64>> {
    let id = match &name.imdb_id {
        Some(imdb_id) => sqlx::query_scalar("SELECT id FROM titles WHERE imdb_id = ?").bind(imdb_id).fetch_optional(&app.kit.db).await?,
        None => {
            sqlx::query_scalar("SELECT title_id FROM import_matches WHERE user_id = ? AND name = ? AND year = ?")
                .bind(user_id)
                .bind(&name.name)
                .bind(name.year.unwrap_or(0))
                .fetch_optional(&app.kit.db)
                .await?
        }
    };
    Ok(id)
}

async fn one(app: &Movies, name: &Name) -> AppResult<Match> {
    if let Some(imdb_id) = &name.imdb_id {
        return match app.tmdb.find_imdb(imdb_id).await? {
            Some((kind, id)) => sure(app, kind, id).await,
            None => Ok(Match::Missing),
        };
    }
    // Letterboxd führt auch Miniserien. Findet sich im genannten Jahr nichts, noch einmal ohne Jahr.
    let mut candidates: Vec<Title> = vec![];
    for year in if name.year.is_some() { vec![name.year, None] } else { vec![None] } {
        let (films, shows) = tokio::try_join!(app.tmdb.search_films(&name.name, year), app.tmdb.search_shows(&name.name, year))?;
        for title in films.into_iter().chain(shows) {
            if !candidates.iter().any(|c| (c.kind, c.tmdb_id) == (title.kind, title.tmdb_id)) {
                candidates.push(title);
            }
        }
        if let Some((kind, id)) = pick(name, &candidates) {
            return sure(app, kind, id).await;
        }
    }
    if candidates.is_empty() {
        return Ok(Match::Missing);
    }
    // Das Wahrscheinlichste zuerst, sonst fällt es am Ende der Liste weg.
    let off = |t: &Title| name.year.zip(t.year).map_or(i64::MAX, |(a, b)| (a - b).abs());
    candidates.sort_by_key(|t| (!same_name(name, t), off(t), std::cmp::Reverse(t.tmdb_votes)));
    candidates.truncate(MAX_CANDIDATES);
    Ok(Match::Unclear(candidates))
}

async fn sure(app: &Movies, kind: Kind, id: i64) -> AppResult<Match> {
    match titles::from_tmdb(app, kind, id).await {
        Ok(id) => Ok(Match::Sure(id)),
        Err(AppError::NotFound) => Ok(Match::Missing),
        Err(err) => Err(err),
    }
}

fn same_name(name: &Name, title: &Title) -> bool {
    plain(&title.title) == plain(&name.name) || plain(&title.original_title) == plain(&name.name)
}

/// Eindeutig heißt: gleicher Name und gleiches Jahr, notfalls ein Jahr daneben. Bei mehreren
/// gewinnt nur einer, der ungleich bekannter ist als die übrigen. Eine Serie gewinnt so nie gegen
/// einen Film: Letterboxd ist für Filme da, auch für ganz unbekannte.
fn pick(name: &Name, candidates: &[Title]) -> Option<(Kind, i64)> {
    let year = name.year?;
    for tolerance in 0..=1 {
        let mut hits: Vec<&Title> = candidates.iter().filter(|t| same_name(name, t)).filter(|t| t.year.is_some_and(|y| (y - year).abs() <= tolerance)).collect();
        hits.sort_by_key(|t| std::cmp::Reverse(t.tmdb_votes));
        let votes = |i: usize| hits.get(i).and_then(|t| t.tmdb_votes).unwrap_or(0);
        let Some(first) = hits.first() else { continue };
        let beats_film = first.kind == Kind::Serie && hits.iter().any(|t| t.kind == Kind::Film);
        let known = votes(0) >= 50 && votes(0) >= 20 * votes(1);
        return (hits.len() == 1 || (known && !beats_film)).then_some((first.kind, first.tmdb_id));
    }
    None
}

/// Ohne Satzzeichen, Leerzeichen und Großschreibung. „Se7en!“ und „se7en“ sind gleich.
fn plain(name: &str) -> String {
    let short: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    if short.is_empty() { name.trim().to_string() } else { short }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(tmdb_id: i64, title: &str, year: i64, votes: i64) -> Title {
        Title { kind: Kind::Film, tmdb_id, imdb_id: None, title: title.into(), original_title: title.into(), year: Some(year), poster: None, tmdb_rating: None, tmdb_votes: Some(votes), seasons: None, runtime: None, about: Default::default(), season_list: vec![], dates: vec![], people: vec![], countries: None, saga: None }
    }

    #[test]
    fn nur_eindeutiges_gilt_als_sicher() {
        let name = |name: &str, year| Name { imdb_id: None, name: name.into(), year };
        let films = [title(1, "Dune: Part One", 2021, 9000), title(2, "Heat", 1995, 7000), title(3, "Heat", 1995, 3), title(4, "Heat", 1986, 80), title(5, "Twin", 2000, 60), title(6, "Twin", 2000, 40)];
        assert_eq!(pick(&name("HEAT!", Some(1995)), &films), Some((Kind::Film, 2)));
        assert_eq!(pick(&name("Heat", Some(1987)), &films), Some((Kind::Film, 4)));
        assert_eq!(pick(&name("Heat", Some(2010)), &films), None);
        assert_eq!(pick(&name("Heat", None), &films), None);
        assert_eq!(pick(&name("Dune", Some(2021)), &films), None);
        assert_eq!(pick(&name("Twin", Some(2000)), &films), None);
    }

    #[test]
    fn serie_zaehlt_mit_aber_verdraengt_keinen_film() {
        let show = |id, name: &str, year, votes| Title { kind: Kind::Serie, ..title(id, name, year, votes) };
        let name = |name: &str, year| Name { imdb_id: None, name: name.into(), year: Some(year) };
        let all = [show(1, "Arcane", 2021, 4000), show(2, "After Life", 2019, 900), title(3, "After Life", 2009, 700),
            show(4, "Bodyguard", 2018, 3000), title(5, "Bodyguard", 2018, 0), title(6, "Heat", 1995, 7000), show(7, "Heat", 1995, 2),
            show(8, "Dark", 2017, 500), title(9, "Dark", 2017, 400)];
        assert_eq!(pick(&name("ARCANE", 2021), &all), Some((Kind::Serie, 1)));
        assert_eq!(pick(&name("After Life", 2018), &all), Some((Kind::Serie, 2)));
        assert_eq!(pick(&name("Bodyguard", 2018), &all), None);
        assert_eq!(pick(&name("Heat", 1995), &all), Some((Kind::Film, 6)));
        assert_eq!(pick(&name("Dark", 2017), &all), None);
    }
}
