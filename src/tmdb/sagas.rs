//! Filmreihen, bei TMDB „Collections“.

use bauhaus_kit::AppResult;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{is_image_path, known, rows, Tmdb, GERMAN};

#[derive(Deserialize)]
struct RawSaga {
    name: String,
    parts: Vec<Value>,
}

pub struct Saga {
    pub name: String,
    /// In der Reihenfolge, in der sie erschienen sind oder erscheinen. Ohne Datum fehlen sie.
    pub films: Vec<SagaFilm>,
}

#[derive(Serialize)]
pub struct SagaFilm {
    pub tmdb_id: i64,
    pub title: String,
    pub poster: Option<String>,
    pub day: String,
}

/// „John Wick Filmreihe“ und „John Wick Collection“ werden zu „John Wick“.
fn short(name: &str) -> &str {
    let name = name.trim();
    let short = ["(Filmreihe)", "Filmreihe", "(Reihe)", "Collection"].iter().find_map(|end| name.strip_suffix(end)).unwrap_or(name);
    let short = short.trim_end_matches([' ', '-', '–']);
    if short.is_empty() { name } else { short }
}

impl Tmdb {
    pub async fn saga(&self, id: i64) -> AppResult<Saga> {
        known(id)?;
        let raw: RawSaga = self.get(&format!("/collection/{id}"), &[GERMAN]).await?;
        let mut films: Vec<SagaFilm> = rows(raw.parts)
            .filter_map(|film| {
                let day = film.release_date.filter(|d| !d.is_empty())?;
                Some(SagaFilm { tmdb_id: film.id, title: film.title, poster: film.poster_path.filter(|p| is_image_path(p)), day })
            })
            .collect();
        films.sort_by(|a, b| a.day.cmp(&b.day).then(a.tmdb_id.cmp(&b.tmdb_id)));
        Ok(Saga { name: short(&raw.name).into(), films })
    }
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn name_ohne_anhang() {
        for (name, expected) in [("John Wick Filmreihe", "John Wick"), ("Dune (Filmreihe)", "Dune"), ("Alien Collection", "Alien"), ("Der Pate", "Der Pate"), ("Filmreihe", "Filmreihe")] {
            assert_eq!(short(name), expected);
        }
    }
}
