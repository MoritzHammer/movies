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
    let mut candidates = app.tmdb.search_films(&name.name, name.year).await?;
    if candidates.is_empty() && name.year.is_some() {
        candidates = app.tmdb.search_films(&name.name, None).await?;
    }
    match pick(name, &candidates) {
        Some(id) => sure(app, Kind::Film, id).await,
        None if candidates.is_empty() => Ok(Match::Missing),
        None => {
            candidates.truncate(MAX_CANDIDATES);
            Ok(Match::Unclear(candidates))
        }
    }
}

async fn sure(app: &Movies, kind: Kind, id: i64) -> AppResult<Match> {
    match titles::title_id(app, kind, id).await {
        Ok(id) => Ok(Match::Sure(id)),
        Err(AppError::NotFound) => Ok(Match::Missing),
        Err(err) => Err(err),
    }
}

/// Eindeutig heißt: gleicher Name und gleiches Jahr, notfalls ein Jahr daneben. Bei mehreren
/// gewinnt nur einer, der ungleich bekannter ist als die übrigen.
fn pick(name: &Name, candidates: &[Title]) -> Option<i64> {
    let year = name.year?;
    let same = |t: &&Title| plain(&t.title) == plain(&name.name) || plain(&t.original_title) == plain(&name.name);
    for tolerance in 0..=1 {
        let mut hits: Vec<&Title> = candidates.iter().filter(same).filter(|t| t.year.is_some_and(|y| (y - year).abs() <= tolerance)).collect();
        hits.sort_by_key(|t| std::cmp::Reverse(t.tmdb_votes));
        let votes = |i: usize| hits.get(i).and_then(|t| t.tmdb_votes).unwrap_or(0);
        match hits.len() {
            0 => {}
            1 => return Some(hits[0].tmdb_id),
            _ if votes(0) >= 50 && votes(0) >= 20 * votes(1) => return Some(hits[0].tmdb_id),
            _ => return None,
        }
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
        Title { kind: Kind::Film, tmdb_id, imdb_id: None, title: title.into(), original_title: title.into(), year: Some(year), poster: None, tmdb_rating: None, tmdb_votes: Some(votes), seasons: None, runtime: None, about: Default::default(), season_list: vec![] }
    }

    #[test]
    fn nur_eindeutiges_gilt_als_sicher() {
        let name = |name: &str, year| Name { imdb_id: None, name: name.into(), year };
        let films = [title(1, "Dune: Part One", 2021, 9000), title(2, "Heat", 1995, 7000), title(3, "Heat", 1995, 3), title(4, "Heat", 1986, 80), title(5, "Twin", 2000, 60), title(6, "Twin", 2000, 40)];
        assert_eq!(pick(&name("HEAT!", Some(1995)), &films), Some(2));
        assert_eq!(pick(&name("Heat", Some(1987)), &films), Some(4));
        assert_eq!(pick(&name("Heat", Some(2010)), &films), None);
        assert_eq!(pick(&name("Heat", None), &films), None);
        assert_eq!(pick(&name("Dune", Some(2021)), &films), None);
        assert_eq!(pick(&name("Twin", Some(2000)), &films), None);
    }
}
