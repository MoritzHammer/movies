//! Tagebuch: eine Zeile je Sichtung, mit Datum, freiwilliger Bewertung und Notiz, je Nutzer getrennt.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser, Kit};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};

use crate::{corrections, titles, tmdb::Kind, together, watchlist, Movies};

/// Reicht auch für lange Kritiken aus Letterboxd.
pub const MAX_NOTE: usize = 5000;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/diary", get(list).post(create))
        .route("/diary/{id}", put(update).delete(remove))
        .route("/diary/{id}/restore", post(restore))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Entry {
    id: i64,
    kind: Kind,
    tmdb_id: i64,
    title: String,
    original_title: String,
    year: Option<i64>,
    poster: Option<String>,
    tmdb_rating: Option<f64>,
    tmdb_votes: Option<i64>,
    seasons: Option<i64>,
    runtime: Option<i64>,
    /// Folgen dieser Staffel oder aller Staffeln, die am Tag des Schauens schon erschienen waren.
    episodes: Option<i64>,
    season: Option<i64>,
    /// „2024-05-01“, nur „2024“, „-2024“ für „vor 2024“ oder leer, wenn der Tag nicht bekannt ist.
    watched_on: String,
    rating: Option<i64>,
    note: Option<String>,
    /// Wie bald man den Titel noch einmal sehen will, siehe `priority`. Gilt dem Titel, nicht dieser Sichtung.
    pub priority: Option<i64>,
}

#[derive(Clone, Default, Deserialize)]
pub struct Viewing {
    /// Ein Tag, nur ein Jahr, „-2024“ für „vor 2024“ oder leer für „weiß nicht mehr“.
    watched_on: String,
    pub rating: Option<i64>,
    /// Nur bei Serien. Ohne Angabe gilt der Eintrag für die ganze Serie.
    pub season: Option<i64>,
    note: Option<String>,
}

#[derive(Deserialize)]
struct NewViewing {
    kind: Kind,
    tmdb_id: i64,
    /// Wer dabei war und die Sichtung angeboten bekommt, siehe `together`. Ohne Angabe bleibt die letzte Auswahl.
    with: Option<Vec<i64>>,
    #[serde(flatten)]
    viewing: Viewing,
}

/// Wann etwas gesehen wurde, so wie es in `viewings` steht (Migration 0034).
pub struct When {
    day: String,
    vague: Option<&'static str>,
    before: Option<i64>,
}

impl When {
    pub fn unknown() -> Self {
        Self { day: "0001-01-01".into(), vague: Some("offen"), before: None }
    }

    /// Ob der Tag gültig ist, prüft der Aufrufer.
    fn parse(text: &str) -> Self {
        match text.len() {
            0 => Self::unknown(),
            4 => Self { day: format!("{text}-01-01"), vague: Some("jahr"), before: None },
            _ => match text.strip_prefix('-').and_then(|year| year.parse().ok()) {
                Some(year) if (1900..=9999).contains(&year) => Self { before: Some(year), ..Self::unknown() },
                _ => Self { day: text.into(), vague: None, before: None },
            },
        }
    }

    /// Der Tag, der gültig und vergangen sein muss.
    fn limit(&self) -> String {
        self.before.map_or_else(|| self.day.clone(), |year| format!("{year}-01-01"))
    }
}

impl Viewing {
    pub async fn check(&mut self, kit: &Kit) -> AppResult<When> {
        self.note = self.note.take().map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        if self.note.as_ref().is_some_and(|n| n.chars().count() > MAX_NOTE) {
            return Err(AppError::bad("Die Notiz hat höchstens 5000 Zeichen."));
        }
        if self.season.is_some_and(|s| s < 1) {
            return Err(AppError::bad("Diese Staffel gibt es nicht."));
        }
        if self.rating.is_some_and(|r| !(1..=10).contains(&r)) {
            return Err(AppError::bad("Die Bewertung liegt zwischen einem halben und fünf Sternen."));
        }
        let when = When::parse(&self.watched_on);
        // Ein Tag Spielraum, weil es anderswo schon morgen sein kann.
        let (valid, past): (bool, bool) = sqlx::query_as("SELECT date(?1) IS ?1, ?1 <= date('now', '+1 day')")
            .bind(when.limit())
            .fetch_one(&kit.db)
            .await?;
        if !valid {
            return Err(AppError::bad("Das Datum ist ungültig."));
        }
        if !past {
            return Err(AppError::bad("Das Datum liegt in der Zukunft."));
        }
        Ok(when)
    }
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Entry>>> {
    Ok(Json(entries(&app, &user, None).await?))
}

/// Eigene Einträge, neueste zuerst, auf Wunsch nur zu einem Titel.
pub async fn entries(app: &Movies, user: &CurrentUser, only: Option<(Kind, i64)>) -> AppResult<Vec<Entry>> {
    let rows = sqlx::query_as(
        "SELECT v.id, t.kind, t.tmdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster, t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime,
            (SELECT SUM(s.episodes) FROM title_seasons s WHERE s.title_id = t.id AND (s.season = v.season OR (v.season IS NULL AND s.air_date <= v.seen_by))) AS episodes,
            v.season, v.watched AS watched_on, v.rating, v.note, r.priority
         FROM viewings v JOIN titles t ON t.id = v.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = v.user_id
         LEFT JOIN rewatches r ON r.title_id = t.id AND r.user_id = v.user_id
         WHERE v.user_id = ?1 AND v.deleted_at IS NULL AND (?2 IS NULL OR (t.kind = ?2 AND t.tmdb_id = ?3))
         ORDER BY v.watched_on DESC, v.watched DESC, v.id DESC",
    )
    .bind(user.id)
    .bind(only.map(|o| o.0))
    .bind(only.map(|o| o.1))
    .fetch_all(&app.kit.db)
    .await?;
    Ok(rows)
}

/// Gesehenes verschwindet von der Watchlist. Eine einzelne Staffel lässt die Serie dort stehen,
/// außer es war die letzte einer Serie, die man gerade schaut.
async fn create(State(app): State<Movies>, user: CurrentUser, Json(mut input): Json<NewViewing>) -> AppResult<(StatusCode, Json<serde_json::Value>)> {
    let when = input.viewing.check(&app.kit).await?;
    if input.kind == Kind::Film && input.viewing.season.is_some() {
        return Err(AppError::bad("Staffeln gibt es nur bei Serien."));
    }
    let title_id = titles::title_id(&app, &user, input.kind, input.tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    let (id, watchlist_id) = enter(&mut tx, &user, title_id, &when, &input.viewing).await?;
    if let Some(with) = &input.with {
        together::offer_viewing(&mut tx, &user, title_id, with, id).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id, "watchlist_id": watchlist_id }))))
}

/// „Schon gesehen“ im Filmsucher: ein Eintrag ohne Datum und Sterne.
pub async fn enter_seen(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64) -> AppResult<(i64, Option<i64>)> {
    enter(tx, user, title_id, &When::unknown(), &Viewing::default()).await
}

/// Gibt den Eintrag zurück und die Zeile, die dafür von der Watchlist ging.
pub async fn enter(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64, when: &When, viewing: &Viewing) -> AppResult<(i64, Option<i64>)> {
    let id: i64 = sqlx::query_scalar("INSERT INTO viewings (user_id, title_id, watched_on, vague, before_year, rating, season, note) VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(user.id)
        .bind(title_id)
        .bind(&when.day)
        .bind(when.vague)
        .bind(when.before)
        .bind(viewing.rating)
        .bind(viewing.season)
        .bind(&viewing.note)
        .fetch_one(&mut **tx)
        .await?;
    corrections::forget_removal(tx, user, title_id).await?;
    let watchlist_id = match viewing.season {
        None => watchlist::take_off(tx, user, title_id).await?,
        Some(season) => watchlist::finish(tx, user, title_id, season).await?,
    };
    Ok((id, watchlist_id))
}

async fn update(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Json(mut input): Json<Viewing>) -> AppResult<StatusCode> {
    let when = input.check(&app.kit).await?;
    // Geändertes gilt als von Hand eingetragen, damit kein Import es überschreibt.
    // Bei Filmen bleibt die Staffel leer, egal was ankommt.
    let done = sqlx::query(
        "UPDATE viewings SET watched_on = ?, vague = ?, before_year = ?, rating = ?, note = ?, source = NULL,
            season = CASE WHEN (SELECT kind FROM titles WHERE id = title_id) = 'serie' THEN ? END
         WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(when.day)
    .bind(when.vague)
    .bind(when.before)
    .bind(input.rating)
    .bind(input.note)
    .bind(input.season)
    .bind(id)
    .bind(user.id)
    .execute(&app.kit.db)
    .await?;
    found(done.rows_affected())
}

/// Löschen setzt nur eine Marke, damit „Rückgängig“ alles zurückbringt.
async fn remove(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    set_deleted(&app.kit, &user, id, true).await
}

async fn restore(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    set_deleted(&app.kit, &user, id, false).await
}

async fn set_deleted(kit: &Kit, user: &CurrentUser, id: i64, deleted: bool) -> AppResult<StatusCode> {
    let done = sqlx::query(
        "UPDATE viewings SET deleted_at = CASE WHEN ?1 THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END
         WHERE id = ?2 AND user_id = ?3 AND (deleted_at IS NULL) = ?1",
    )
    .bind(deleted)
    .bind(id)
    .bind(user.id)
    .execute(&kit.db)
    .await?;
    found(done.rows_affected())
}

pub fn found(rows: u64) -> AppResult<StatusCode> {
    if rows == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::{app, app_with, UNREACHABLE};

    fn heat(date: &str, rating: Option<i64>) -> Option<Value> {
        Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": date, "rating": rating }))
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("isolation").await;
        let (status, entry) = call(&app, "alice", "POST", "/api/diary", heat("2026-01-02", Some(9))).await;
        assert_eq!(status, 201);
        let path = format!("/api/diary/{}", entry["id"]);
        let change = Some(json!({ "watched_on": "2026-01-03", "rating": 1 }));

        assert_eq!(call(&app, "bob", "GET", "/api/diary", None).await, (200, json!([])));
        assert_eq!(call(&app, "bob", "PUT", &path, change).await.0, 404);
        assert_eq!(call(&app, "bob", "DELETE", &path, None).await.0, 404);
        assert_eq!(call(&app, "alice", "DELETE", &path, None).await.0, 204);
        assert_eq!(call(&app, "bob", "POST", &format!("{path}/restore"), None).await.0, 404);
        assert_eq!(call(&app, "alice", "POST", &format!("{path}/restore"), None).await.0, 204);

        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!(
            list,
            json!([{ "id": entry["id"], "kind": "film", "tmdb_id": 949, "title": "Heat", "original_title": "Heat", "year": 1995, "poster": "/heat.jpg",
                "tmdb_rating": 7.9, "tmdb_votes": 7000, "seasons": null, "runtime": 170, "episodes": null, "season": null, "watched_on": "2026-01-02", "rating": 9, "note": null, "priority": null }])
        );
    }

    #[tokio::test]
    async fn jede_sichtung_ist_ein_eigener_eintrag() {
        let (movies, app) = app("sichtungen").await;
        for (date, rating) in [("2025-05-01", Some(7)), ("2026-01-02", None)] {
            assert_eq!(call(&app, "alice", "POST", "/api/diary", heat(date, rating)).await.0, 201);
        }
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        let short: Vec<_> = list.as_array().unwrap().iter().map(|e| (e["watched_on"].as_str().unwrap(), e["rating"].as_i64())).collect();
        assert_eq!(short, [("2026-01-02", None), ("2025-05-01", Some(7))]);
        let films: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM titles").fetch_one(&movies.kit.db).await.unwrap();
        assert_eq!(films, 1);

        let path = format!("/api/diary/{}", list[0]["id"]);
        assert_eq!(call(&app, "alice", "PUT", &path, Some(json!({ "watched_on": "2024-02-29", "rating": 10 }))).await.0, 204);
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!((&list[1]["watched_on"], &list[1]["rating"]), (&json!("2024-02-29"), &json!(10)));
        assert_eq!(list[0]["rating"], 7);
    }

    #[tokio::test]
    async fn eingaben_werden_geprueft() {
        let (_, app) = app("eingaben").await;
        for (date, rating) in [("2026-02-30", None), ("gestern", None), ("now", None), ("2999-01-01", None), ("2026-01-02", Some(0)), ("2026-01-02", Some(11))] {
            let (status, body) = call(&app, "alice", "POST", "/api/diary", heat(date, rating)).await;
            assert_eq!(status, 400, "{date}");
            assert!(body["message"].is_string());
        }
        let unknown = Some(json!({ "kind": "film", "tmdb_id": 5, "watched_on": "2026-01-02" }));
        assert_eq!(call(&app, "alice", "POST", "/api/diary", unknown).await.0, 404);
        for extra in [json!({ "season": 1 }), json!({ "kind": "serie", "tmdb_id": 1396, "season": 0 }), json!({ "note": "x".repeat(super::MAX_NOTE + 1) })] {
            let mut body = heat("2026-01-02", None).unwrap();
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            assert_eq!(call(&app, "alice", "POST", "/api/diary", Some(body)).await.0, 400, "{extra}");
        }
    }

    #[tokio::test]
    async fn bekannte_filme_gehen_auch_ohne_tmdb() {
        let (movies, app) = app_with("ausfall", UNREACHABLE.into()).await;
        assert_eq!(call(&app, "alice", "POST", "/api/diary", heat("2026-01-02", None)).await.0, 502);
        sqlx::query("INSERT INTO titles (kind, tmdb_id, title, original_title) VALUES ('film', 949, 'Heat', 'Heat')")
            .execute(&movies.kit.db)
            .await
            .unwrap();
        assert_eq!(call(&app, "alice", "POST", "/api/diary", heat("2026-01-02", None)).await.0, 201);
        let (status, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!((status, &list[0]["title"]), (200, &json!("Heat")));
    }

    #[tokio::test]
    async fn staffel_und_notiz_lassen_sich_aendern() {
        let (_, app) = app("staffel").await;
        let body = json!({ "kind": "serie", "tmdb_id": 1396, "season": 1, "watched_on": "2026-01-02", "note": "  im Zug " });
        let (_, entry) = call(&app, "alice", "POST", "/api/diary", Some(body)).await;
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!((&list[0]["season"], &list[0]["note"], &list[0]["seasons"]), (&json!(1), &json!("im Zug"), &json!(5)));
        assert_eq!(list[0]["episodes"], 3);
        // Ganze Serie im Jahr 2009: Staffel 1 und 2 gab es schon, mehr nicht.
        let whole = json!({ "kind": "serie", "tmdb_id": 1396, "watched_on": "2009-12-31" });
        call(&app, "alice", "POST", "/api/diary", Some(whole)).await;
        assert_eq!(call(&app, "alice", "GET", "/api/diary", None).await.1[1]["episodes"], 13);
        let path = format!("/api/diary/{}", entry["id"]);
        assert_eq!(call(&app, "alice", "PUT", &path, Some(json!({ "watched_on": "2026-01-02", "season": 2, "note": " " }))).await.0, 204);
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert_eq!((&list[0]["season"], &list[0]["note"]), (&json!(2), &Value::Null));
    }

    /// Nachgetragenes: nur das Jahr oder gar kein Tag. Genaue Tage stehen im selben Jahr davor, Unbekanntes ganz hinten.
    #[tokio::test]
    async fn nachtragen_geht_auch_ohne_genauen_tag() {
        let (movies, app) = app("nachtragen-datum").await;
        for date in ["", "2024", "2024-01-01", "2025-05-01"] {
            assert_eq!(call(&app, "alice", "POST", "/api/diary", heat(date, None)).await.0, 201, "{date}");
        }
        for date in ["2999", "24", "20x4", "0000-00-00", "-2999", "-20x4", "-0024"] {
            assert_eq!(call(&app, "alice", "POST", "/api/diary", heat(date, None)).await.0, 400, "{date}");
        }
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        let dates: Vec<_> = list.as_array().unwrap().iter().map(|e| e["watched_on"].as_str().unwrap()).collect();
        assert_eq!(dates, ["2025-05-01", "2024-01-01", "2024", ""]);

        // Sterne lassen sich nachreichen, und der genaue Tag auch.
        let path = format!("/api/diary/{}", list[2]["id"]);
        for date in ["2024", "-2026", "2024-07-03", "-2025", ""] {
            assert_eq!(call(&app, "alice", "PUT", &path, Some(json!({ "watched_on": date, "rating": 8 }))).await.0, 204);
            let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
            assert!(list.as_array().unwrap().iter().any(|e| e["watched_on"] == date && e["rating"] == 8), "{date}");
        }

        // Spätester möglicher Tag: das Ende des Jahres, aber nie nach dem Eintragen.
        sqlx::query("UPDATE viewings SET watched_on = '2026-01-01', vague = 'jahr', created_at = '2026-06-05T10:00:00Z'").execute(&movies.kit.db).await.unwrap();
        let day: String = sqlx::query_scalar("SELECT seen_by FROM viewings").fetch_one(&movies.kit.db).await.unwrap();
        assert_eq!(day, "2026-06-05");
        sqlx::query("UPDATE viewings SET watched_on = '2024-01-01'").execute(&movies.kit.db).await.unwrap();
        let day: String = sqlx::query_scalar("SELECT seen_by FROM viewings").fetch_one(&movies.kit.db).await.unwrap();
        assert_eq!(day, "2024-12-31");
        sqlx::query("UPDATE viewings SET watched_on = '0001-01-01', vague = 'offen', before_year = 2024").execute(&movies.kit.db).await.unwrap();
        let day: (String, String) = sqlx::query_as("SELECT watched, seen_by FROM viewings").fetch_one(&movies.kit.db).await.unwrap();
        assert_eq!(day, ("-2024".into(), "2023-12-31".into()));
    }
}
