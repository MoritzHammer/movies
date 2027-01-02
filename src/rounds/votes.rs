//! Ja, Nein und „Schon gesehen“ zu einem Film der Runde, und das Match, sobald alle dasselbe wollen.

use axum::http::StatusCode;
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use sqlx::{Sqlite, Transaction};

use super::{decisions, members, seat_of, Round, Vote};
use crate::{diary, Movies};

/// `seen` ist der Titel bei „Schon gesehen“. Die anderen sehen darin nur ein Nein.
pub(super) async fn cast(app: &Movies, round: Round, viewer: Option<&CurrentUser>, input: Vote, seen: Option<i64>) -> AppResult<StatusCode> {
    let seat = seat_of(app, &round, viewer.map(|u| u.id)).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    // Ein anderer war schneller, und es gibt schon ein Match. Diese Stimme käme zu spät.
    if sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM round_films WHERE round_id = ? AND matched = 1)").bind(round.id).fetch_one(&mut *tx).await? {
        return Ok(StatusCode::NO_CONTENT);
    }
    let genres: Option<Option<String>> = sqlx::query_scalar("SELECT genres FROM round_films WHERE round_id = ? AND tmdb_id = ?").bind(round.id).bind(input.tmdb_id).fetch_optional(&mut *tx).await?;
    let genres = genres.ok_or(AppError::NotFound)?;
    if let Some(user) = viewer {
        take_back_seen(&mut tx, user, seat, input.tmdb_id).await?;
    }
    match input.yes {
        Some(yes) => sqlx::query("INSERT OR REPLACE INTO round_votes (round_id, tmdb_id, person_id, yes) VALUES (?, ?, ?, ?)").bind(round.id).bind(input.tmdb_id).bind(seat).bind(yes),
        None => sqlx::query("DELETE FROM round_votes WHERE tmdb_id = ? AND person_id = ?").bind(input.tmdb_id).bind(seat),
    }
    .execute(&mut *tx)
    .await?;
    // Von einem Gast bleibt nichts, und allein auch nicht.
    if let Some(user) = viewer.filter(|_| !round.alone()) {
        // Gesehen sagt nichts darüber, ob man ihn wollte.
        decisions::remember(&mut tx, user.id, round.kind, input.tmdb_id, input.yes.filter(|_| seen.is_none()), genres).await?;
    }
    if let (Some(user), Some(title_id)) = (viewer, seen) {
        let known: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM viewings WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL)").bind(user.id).bind(title_id).fetch_one(&mut *tx).await?;
        if !known {
            let (viewing_id, watchlist_id) = diary::enter_seen(&mut tx, user, title_id).await?;
            sqlx::query("UPDATE round_votes SET viewing_id = ?, watchlist_id = ? WHERE person_id = ? AND tmdb_id = ?").bind(viewing_id).bind(watchlist_id).bind(seat).bind(input.tmdb_id).execute(&mut *tx).await?;
        }
    }
    tx.commit().await?;
    settle(app, &round).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Wer seine Stimme ändert, nimmt auch zurück, was „Schon gesehen“ eingetragen hat.
async fn take_back_seen(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, seat: i64, tmdb_id: i64) -> AppResult<()> {
    let old: Option<(Option<i64>, Option<i64>)> = sqlx::query_as("SELECT viewing_id, watchlist_id FROM round_votes WHERE person_id = ? AND tmdb_id = ?").bind(seat).bind(tmdb_id).fetch_optional(&mut **tx).await?;
    if let Some((Some(viewing_id), watchlist_id)) = old {
        sqlx::query("UPDATE viewings SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ? AND deleted_at IS NULL").bind(viewing_id).bind(user.id).execute(&mut **tx).await?;
        sqlx::query("UPDATE watchlist SET deleted_at = NULL WHERE id = ? AND user_id = ?").bind(watchlist_id).bind(user.id).execute(&mut **tx).await?;
    }
    Ok(())
}

/// Sucht bei „Bis zum Match“ einen Film, zu dem alle Ja gesagt haben, mindestens zwei. Wer aufgehört hat, zählt nur, soweit er abgestimmt hat.
pub(super) async fn settle(app: &Movies, round: &Round) -> AppResult<()> {
    if !round.until_match {
        return Ok(());
    }
    let seats: Vec<i64> = members(app, round).await?.iter().filter_map(|m| m.seat).collect();
    sqlx::query(
        "UPDATE round_films SET matched = 1 WHERE round_id = ?1 AND NOT EXISTS (SELECT 1 FROM round_films WHERE round_id = ?1 AND matched = 1) AND tmdb_id = (
            SELECT f.tmdb_id FROM round_films f JOIN round_people p ON p.round_id = f.round_id AND p.id IN (SELECT value FROM json_each(?2))
            LEFT JOIN round_votes v ON v.person_id = p.id AND v.tmdb_id = f.tmdb_id
            WHERE f.round_id = ?1 AND f.matched = 0 GROUP BY f.tmdb_id HAVING TOTAL(v.yes) >= 2 AND MIN(COALESCE(v.yes, p.stopped)) = 1 ORDER BY f.position LIMIT 1)",
    )
    .bind(round.id)
    .bind(serde_json::to_string(&seats)?)
    .execute(&app.kit.db)
    .await?;
    Ok(())
}
