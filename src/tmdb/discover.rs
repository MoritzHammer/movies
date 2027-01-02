//! Filme zum Entdecken: die bestbewerteten bei TMDB und gute Filme eines Genres.

use bauhaus_kit::AppResult;

use super::{Kind, RawPage, Title, Tmdb, GERMAN};

/// Bei TMDB 20 Filme je Seite, zusammen also 100.
const TOP_PAGES: u32 = 5;

/// Zeichentrick, Dokumentationen, Kinderserien, Reality und Soaps. TMDB führt sie auch unter „Komödie“ oder „Drama“, und
/// dort verdrängten sie, was man damit meint.
const SPECIAL: [i64; 5] = [16, 99, 10762, 10764, 10766];
/// Fernsehfilme, Nachrichten und Talkshows.
const NEVER: [i64; 3] = [10770, 10763, 10767];

/// Ab wann ein Film für eine Gruppe gut genug ist: Durchschnitt und Zahl der Stimmen bei TMDB.
#[derive(Clone, Copy)]
pub struct Bar {
    pub rating: &'static str,
    pub votes: &'static str,
}

impl Tmdb {
    /// Die 100 bestbewerteten Filme, der beste zuerst, auf Wunsch nur aus diesen Jahren.
    /// Nach Jahren filtert TMDB nur über `/discover`. Die Grenzen dort sind die der fertigen Liste: 200 Stimmen, ohne Dokumentar- und Fernsehfilme.
    pub async fn top_rated(&self, from: Option<i64>, to: Option<i64>) -> AppResult<Vec<Title>> {
        let (first, last) = (from.map(|y| format!("{y}-01-01")), to.map(|y| format!("{y}-12-31")));
        let mut query = vec![GERMAN];
        let path = if first.is_none() && last.is_none() {
            "/movie/top_rated"
        } else {
            query.extend([("sort_by", "vote_average.desc"), ("vote_count.gte", "200"), ("without_genres", "99,10755"), ("include_adult", "false")]);
            query.extend(first.as_deref().map(|d| ("primary_release_date.gte", d)));
            query.extend(last.as_deref().map(|d| ("primary_release_date.lte", d)));
            "/discover/movie"
        };
        let page = async |n: u32| -> AppResult<Vec<Title>> {
            let n = n.to_string();
            Ok(self.films(path, &[query.as_slice(), &[("page", n.as_str())]].concat()).await?.0)
        };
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

    /// Eine Seite Filme oder Serien, die in Deutschland bei einem dieser Dienste im Abo oder kostenlos laufen, mit den Nummern
    /// ihrer Genres, dazu die Zahl der Seiten. Mit `buy` zählt jeder Anbieter, auch zum Leihen und Kaufen. Es reicht, wenn eines
    /// der Genres passt. Ohne Dienste oder Genres gilt alles. Die Genres aus `SPECIAL` kommen nur, wenn sie gewünscht sind.
    pub async fn titles_on(&self, kind: Kind, services: &[i64], buy: bool, genres: &[i64], bar: Bar, page: u32) -> AppResult<(Vec<(Title, Vec<i64>)>, u32)> {
        let join = |ids: &[i64], with: &str| ids.iter().map(i64::to_string).collect::<Vec<_>>().join(with);
        let special: Vec<i64> = SPECIAL.into_iter().filter(|g| !genres.contains(g)).collect();
        let (services, wanted, page) = (join(services, "|"), join(genres, "|"), page.to_string());
        let without = if genres.is_empty() { join(&NEVER, ",") } else { join(&[NEVER.as_slice(), &special].concat(), ",") };
        let mut query = vec![("page", page.as_str()), ("sort_by", "vote_count.desc"), ("vote_average.gte", bar.rating), ("vote_count.gte", bar.votes), ("include_adult", "false"), ("without_genres", without.as_str()), GERMAN];
        if kind == Kind::Film {
            query.push(("with_runtime.gte", "60"));
        }
        if buy {
            query.extend([("watch_region", "DE"), ("with_watch_monetization_types", "flatrate|free|ads|rent|buy")]);
        } else if !services.is_empty() {
            query.extend([("watch_region", "DE"), ("with_watch_monetization_types", "flatrate|free|ads"), ("with_watch_providers", services.as_str())]);
        }
        if !genres.is_empty() {
            query.push(("with_genres", wanted.as_str()));
        }
        let found: RawPage = self.get(&format!("/discover/{}", kind.path()), &query).await?;
        let pages = found.total_pages.min(500);
        let title = |mut raw: super::Raw| {
            let genres = std::mem::take(&mut raw.genre_ids);
            (raw.into_title(kind), genres)
        };
        Ok((found.rows().map(title).collect(), pages))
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
