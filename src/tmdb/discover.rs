//! Filme zum Entdecken: die bestbewerteten bei TMDB und gute Filme eines Genres.

use bauhaus_kit::AppResult;

use super::{Kind, RawPage, Title, Tmdb, GERMAN};

/// Bei TMDB 20 Filme je Seite, zusammen also 100.
const TOP_PAGES: u32 = 5;

impl Tmdb {
    /// Die 100 bestbewerteten Filme, der beste zuerst.
    pub async fn top_rated(&self) -> AppResult<Vec<Title>> {
        let page = async |n: u32| -> AppResult<Vec<Title>> { Ok(self.films("/movie/top_rated", &[("page", &n.to_string()), GERMAN]).await?.0) };
        let (a, b, c, d, e) = tokio::try_join!(page(1), page(2), page(3), page(4), page(TOP_PAGES))?;
        let mut films: Vec<Title> = vec![];
        for film in [a, b, c, d, e].into_iter().flatten() {
            // Verschiebt sich die Liste zwischen zwei Abfragen, käme ein Film doppelt.
            if films.iter().all(|f| f.tmdb_id != film.tmdb_id) {
                films.push(film);
            }
        }
        Ok(films)
    }

    /// Eine Seite guter Filme, auf Wunsch nur aus einem Genre, dazu die Zahl der Seiten.
    /// Gut heißt: ab 6,5 von mindestens 300 Leuten. Kurzfilme zählen nicht.
    pub async fn good_films(&self, genre: Option<i64>, page: u32) -> AppResult<(Vec<Title>, u32)> {
        let (page, genre) = (page.to_string(), genre.map(|g| g.to_string()));
        let mut query = vec![("page", page.as_str()), ("sort_by", "vote_count.desc"), ("vote_average.gte", "6.5"), ("vote_count.gte", "300"), ("with_runtime.gte", "60"), ("include_adult", "false"), GERMAN];
        query.extend(genre.as_deref().map(|g| ("with_genres", g)));
        self.films("/discover/movie", &query).await
    }

    /// Name, Jahr und Plakat ohne alles Weitere, für die Bestenlisten.
    pub async fn brief(&self, kind: Kind, id: i64) -> AppResult<Title> {
        let raw: super::Raw = self.get(&format!("/{}/{id}", kind.path()), &[GERMAN]).await?;
        Ok(raw.into_title(kind))
    }

    async fn films(&self, path: &str, query: &[(&str, &str)]) -> AppResult<(Vec<Title>, u32)> {
        let found: RawPage = self.get(path, query).await?;
        // TMDB liefert höchstens 500 Seiten.
        let pages = found.total_pages.min(500);
        Ok((found.rows().map(|raw| raw.into_title(Kind::Film)).collect(), pages))
    }
}
