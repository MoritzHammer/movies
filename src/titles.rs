//! Filmdaten von TMDB in der eigenen Datenbank, damit das Tagebuch auch ohne TMDB lesbar bleibt.

use std::time::Duration;

use bauhaus_kit::{AppError, AppResult};

use crate::{tmdb::Film, Movies};

/// TMDB erlaubt höchstens 6 Monate. Der Monat Vorsprung überbrückt Ausfälle.
const MAX_AGE: &str = "-5 months";
/// So viele Fehler hintereinander heißen: TMDB ist weg, morgen weiter.
const GIVE_UP_AFTER: u32 = 5;

/// Nummer des Films in der eigenen Datenbank. Unbekannte Filme werden bei TMDB geholt.
pub async fn film_id(app: &Movies, tmdb_id: i64) -> AppResult<i64> {
    let known = sqlx::query_scalar("SELECT id FROM titles WHERE kind = 'film' AND tmdb_id = ?")
        .bind(tmdb_id)
        .fetch_optional(&app.kit.db)
        .await?;
    match known {
        Some(id) => Ok(id),
        None => save(app, app.tmdb.film(tmdb_id).await?).await,
    }
}

async fn save(app: &Movies, film: Film) -> AppResult<i64> {
    let year = film.year();
    let id = sqlx::query_scalar(
        "INSERT INTO titles (kind, tmdb_id, imdb_id, title, original_title, year, poster) VALUES ('film', ?, ?, ?, ?, ?, ?)
         ON CONFLICT (kind, tmdb_id) DO UPDATE SET imdb_id = excluded.imdb_id, title = excluded.title,
            original_title = excluded.original_title, year = excluded.year, poster = excluded.poster, fetched_at = excluded.fetched_at
         RETURNING id",
    )
    .bind(film.id)
    .bind(film.imdb_id.filter(|id| !id.is_empty()))
    .bind(film.title)
    .bind(film.original_title)
    .bind(year)
    .bind(film.poster_path)
    .fetch_one(&app.kit.db)
    .await?;
    Ok(id)
}

pub async fn refresh_daily(app: Movies) {
    let mut day = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
    loop {
        day.tick().await;
        match refresh_old(&app).await {
            Ok(0) => {}
            Ok(count) => tracing::info!(count, "titles refreshed"),
            Err(err) => tracing::warn!(error = ?err, "refreshing titles failed"),
        }
    }
}

/// Holt alte Filmdaten neu. Was sich nicht holen lässt, bleibt stehen und ist morgen wieder dran.
async fn refresh_old(app: &Movies) -> AppResult<u32> {
    let old: Vec<i64> = sqlx::query_scalar(
        "SELECT tmdb_id FROM titles WHERE kind = 'film' AND fetched_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?) ORDER BY fetched_at",
    )
    .bind(MAX_AGE)
    .fetch_all(&app.kit.db)
    .await?;
    let (mut done, mut failed) = (0, 0);
    for tmdb_id in old {
        match app.tmdb.film(tmdb_id).await {
            Ok(film) => {
                save(app, film).await?;
                (done, failed) = (done + 1, 0);
            }
            // Bei TMDB gelöscht: Der eigene Eintrag bleibt trotzdem lesbar.
            Err(AppError::NotFound) => {}
            Err(_) => {
                failed += 1;
                if failed == GIVE_UP_AFTER {
                    break;
                }
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{app, app_with, UNREACHABLE};

    async fn add_old(app: &Movies, tmdb_id: i64) {
        sqlx::query(
            "INSERT INTO titles (kind, tmdb_id, title, original_title, fetched_at)
             VALUES ('film', ?, 'Alter Name', 'Alt', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-6 months'))",
        )
        .bind(tmdb_id)
        .execute(&app.kit.db)
        .await
        .unwrap();
    }

    async fn names(app: &Movies) -> Vec<String> {
        sqlx::query_scalar("SELECT title FROM titles ORDER BY tmdb_id").fetch_all(&app.kit.db).await.unwrap()
    }

    #[tokio::test]
    async fn alte_filmdaten_werden_aufgefrischt() {
        let (app, _) = app("auffrischen").await;
        add_old(&app, 949).await;
        add_old(&app, 999_999).await; // gibt es bei TMDB nicht mehr
        assert_eq!(refresh_old(&app).await.unwrap(), 1);
        assert_eq!(names(&app).await, ["Heat", "Alter Name"]);
    }

    #[tokio::test]
    async fn ausfall_von_tmdb_laesst_filmdaten_stehen() {
        let (app, _) = app_with("auffrischen-ausfall", UNREACHABLE.into()).await;
        add_old(&app, 949).await;
        assert_eq!(refresh_old(&app).await.unwrap(), 0);
        assert_eq!(names(&app).await, ["Alter Name"]);
    }
}
