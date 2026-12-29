//! „Aus meiner Sammlung entfernen“ und „Falscher Titel?“: alle eigenen Einträge eines Titels auf einmal.
//! „Aufräumen“ nimmt nur die Sichtungen ohne Sterne weg und merkt auf Wunsch gleich vor.
//! Die Regel bleibt gespeichert, damit kein Import und kein Feed das Entfernte oder Falsche wieder anlegt.

use std::collections::HashMap;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, post},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection, Transaction};

use crate::{priority, titles, tmdb::Kind, top_ten, watchlist, year_list, Movies};

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/titles/{kind}/{tmdb_id}/mine", delete(remove).put(correct))
        .route("/titles/{kind}/{tmdb_id}/mine/restore", post(restore))
        .route("/titles/{kind}/{tmdb_id}/mine/tidy", post(tidy))
        .route("/titles/{kind}/{tmdb_id}/mine/tidy/undo", post(undo_tidy))
        .with_state(app)
}

/// Alles, was „Rückgängig“ braucht.
#[derive(Default, Serialize, Deserialize)]
struct Before {
    viewings: Vec<OldViewing>,
    /// Zeile auf der Watchlist, die verschwunden ist.
    watchlist: Option<i64>,
    /// Zeile auf der Watchlist, die der richtige Titel dafür bekommen hat.
    listed: Option<i64>,
    favorite: Option<i64>,
    /// Zeilen der Jahreslisten, die verschwunden sind, und die, die der richtige Titel dafür bekommen hat.
    #[serde(default)]
    years: Vec<i64>,
    #[serde(default)]
    listed_years: Vec<i64>,
    /// Frühere Korrekturen, die auf diesen Titel zeigten.
    pointing_here: Vec<i64>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct OldViewing {
    id: i64,
    season: Option<i64>,
    source: Option<String>,
}

#[derive(Deserialize)]
struct Target {
    kind: Kind,
    tmdb_id: i64,
}

#[derive(Deserialize)]
struct Tidy {
    /// Leer heißt Film oder ganze Serie, wie in `viewings`.
    season: Option<i64>,
    /// Zurück auf die Watchlist statt ganz weg.
    watchlist: bool,
}

/// Was „Aufräumen“ geändert hat. Kommt für „Rückgängig“ genau so zurück.
#[derive(Serialize, Deserialize)]
struct Tidied {
    viewings: Vec<i64>,
    listed: Option<i64>,
    /// Der Titel war danach ganz ungesehen. Dann gilt eine Regel wie beim Entfernen.
    whole: bool,
}

type Tx = Transaction<'static, Sqlite>;

/// Regeln eines Nutzers: falscher Titel, richtiger Titel oder keiner, und bis zu welchem Tag sie gelten.
pub struct Rules(HashMap<i64, (Option<i64>, String)>);

impl Rules {
    pub async fn load(db: &mut SqliteConnection, user_id: i64) -> AppResult<Self> {
        let rows: Vec<(i64, Option<i64>, String)> = sqlx::query_as("SELECT title_id, to_title_id, day FROM corrections WHERE user_id = ?").bind(user_id).fetch_all(db).await?;
        Ok(Self(rows.into_iter().map(|(from, to, day)| (from, (to, day))).collect()))
    }

    /// Wohin ein Eintrag von diesem Tag gehört. None heißt: nicht anlegen. Neueres als die Korrektur gilt wie angegeben.
    pub fn apply(&self, title_id: i64, day: &str) -> Option<i64> {
        match self.0.get(&title_id) {
            Some((to, until)) if day <= until.as_str() => *to,
            _ => Some(title_id),
        }
    }
}

/// Von Hand wieder Eingetragenes ist nicht mehr entfernt.
pub async fn forget_removal(db: &mut SqliteConnection, user: &CurrentUser, title_id: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM corrections WHERE user_id = ? AND title_id = ? AND to_title_id IS NULL").bind(user.id).bind(title_id).execute(db).await?;
    Ok(())
}

async fn known(app: &Movies, kind: Kind, tmdb_id: i64) -> AppResult<i64> {
    let id = sqlx::query_scalar("SELECT id FROM titles WHERE kind = ? AND tmdb_id = ?").bind(kind).bind(tmdb_id).fetch_optional(&app.kit.db).await?;
    id.ok_or(AppError::NotFound)
}

async fn viewings_of(tx: &mut Tx, user: &CurrentUser, title_id: i64) -> AppResult<Vec<OldViewing>> {
    Ok(sqlx::query_as("SELECT id, season, source FROM viewings WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL").bind(user.id).bind(title_id).fetch_all(&mut **tx).await?)
}

async fn pointing_here(tx: &mut Tx, user: &CurrentUser, title_id: i64) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar("SELECT title_id FROM corrections WHERE user_id = ? AND to_title_id = ?").bind(user.id).bind(title_id).fetch_all(&mut **tx).await?)
}

/// Nimmt den Titel überall weg außer aus dem Tagebuch und merkt sich, was da war.
async fn take_away(tx: &mut Tx, user: &CurrentUser, title_id: i64) -> AppResult<Before> {
    let before = Before {
        viewings: viewings_of(tx, user, title_id).await?,
        watchlist: watchlist::take_off(tx, user, title_id).await?,
        listed: None,
        favorite: sqlx::query_scalar("DELETE FROM favorites WHERE user_id = ? AND title_id = ? RETURNING position").bind(user.id).bind(title_id).fetch_optional(&mut **tx).await?,
        years: year_list::take_off(tx, user, title_id).await?,
        listed_years: vec![],
        pointing_here: pointing_here(tx, user, title_id).await?,
    };
    if before.viewings.is_empty() && before.watchlist.is_none() && before.favorite.is_none() && before.years.is_empty() {
        return Err(AppError::NotFound);
    }
    Ok(before)
}

async fn remember(tx: &mut Tx, user: &CurrentUser, title_id: i64, to: Option<i64>, before: &Before) -> AppResult<()> {
    // Wer hin und zurück korrigiert, landet wieder beim Anfang.
    sqlx::query("DELETE FROM corrections WHERE user_id = ?1 AND title_id = ?2").bind(user.id).bind(to).execute(&mut **tx).await?;
    sqlx::query("UPDATE corrections SET to_title_id = ? WHERE user_id = ? AND to_title_id = ?").bind(to).bind(user.id).bind(title_id).execute(&mut **tx).await?;
    sqlx::query(
        "INSERT INTO corrections (user_id, title_id, to_title_id, day, before) VALUES (?, ?, ?, date('now', 'localtime', '+1 day'), ?)
         ON CONFLICT (user_id, title_id) DO UPDATE SET to_title_id = excluded.to_title_id, day = excluded.day, before = excluded.before",
    )
    .bind(user.id)
    .bind(title_id)
    .bind(to)
    .bind(serde_json::to_string(before)?)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn remove(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<StatusCode> {
    let title_id = known(&app, kind, tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    remove_all(&mut tx, &user, title_id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_all(tx: &mut Tx, user: &CurrentUser, title_id: i64) -> AppResult<()> {
    let before = take_away(tx, user, title_id).await?;
    delete_viewings(tx, user, &before.viewings).await?;
    remember(tx, user, title_id, None, &before).await
}

async fn delete_viewings(tx: &mut Tx, user: &CurrentUser, viewings: &[OldViewing]) -> AppResult<()> {
    for viewing in viewings {
        sqlx::query("UPDATE viewings SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ?").bind(viewing.id).bind(user.id).execute(&mut **tx).await?;
    }
    Ok(())
}

/// Nimmt alle Sichtungen eines Films, einer ganzen Serie oder einer Staffel weg. Bleibt von einer Serie
/// anderes übrig, etwa eine bewertete Staffel, rührt das niemand an.
async fn tidy(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>, Json(input): Json<Tidy>) -> AppResult<Json<Tidied>> {
    let title_id = known(&app, kind, tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    let (gone, rest): (Vec<_>, Vec<_>) = viewings_of(&mut tx, &user, title_id).await?.into_iter().partition(|v| v.season == input.season);
    if gone.is_empty() {
        return Err(AppError::NotFound);
    }
    let whole = rest.is_empty();
    let viewings = gone.iter().map(|v| v.id).collect();
    let mut listed = None;
    if whole && !input.watchlist {
        remove_all(&mut tx, &user, title_id).await?;
    } else {
        delete_viewings(&mut tx, &user, &gone).await?;
        if input.watchlist {
            listed = watchlist::put_on(&mut tx, &user, title_id).await?;
        }
        if whole {
            let before = Before { viewings: gone, listed, pointing_here: pointing_here(&mut tx, &user, title_id).await?, ..Before::default() };
            remember(&mut tx, &user, title_id, None, &before).await?;
            // Wer den Titel heute noch sieht, soll ihn auch über Letterboxd wieder eintragen können.
            sqlx::query(
                "UPDATE corrections SET day = MAX(date('now', 'localtime', '-1 day'), (SELECT MAX(watched_on) FROM viewings WHERE id IN (SELECT value FROM json_each(?))))
                 WHERE user_id = ? AND title_id = ?",
            )
            .bind(serde_json::to_string(&viewings)?)
            .bind(user.id)
            .bind(title_id)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(Tidied { viewings, listed, whole }))
}

async fn undo_tidy(app: State<Movies>, user: CurrentUser, path: Path<(Kind, i64)>, Json(done): Json<Tidied>) -> AppResult<StatusCode> {
    if done.whole {
        return restore(app, user, path).await;
    }
    let title_id = known(&app, path.0 .0, path.0 .1).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    let back = sqlx::query("UPDATE viewings SET deleted_at = NULL WHERE user_id = ? AND title_id = ? AND deleted_at IS NOT NULL AND id IN (SELECT value FROM json_each(?))")
        .bind(user.id)
        .bind(title_id)
        .bind(serde_json::to_string(&done.viewings)?)
        .execute(&mut *tx)
        .await?;
    if back.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    sqlx::query("UPDATE watchlist SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ? AND title_id = ?").bind(done.listed).bind(user.id).bind(title_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Hängt alles an den richtigen Titel. Datum, Sterne und Notiz bleiben. Danach gilt es als von Hand
/// eingetragen, und eine Staffel bleibt nur, wenn es sie beim richtigen Titel gibt.
async fn correct(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>, Json(target): Json<Target>) -> AppResult<StatusCode> {
    if (kind, tmdb_id) == (target.kind, target.tmdb_id) {
        return Err(AppError::bad("Das ist derselbe Titel."));
    }
    let title_id = known(&app, kind, tmdb_id).await?;
    let to = titles::title_id(&app, &user, target.kind, target.tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    let mut before = take_away(&mut tx, &user, title_id).await?;
    sqlx::query(
        "UPDATE viewings SET title_id = ?1, source = NULL, season = CASE WHEN season <= (SELECT seasons FROM titles WHERE id = ?1 AND kind = 'serie') THEN season END
         WHERE user_id = ?2 AND title_id = ?3 AND deleted_at IS NULL",
    )
    .bind(to)
    .bind(user.id)
    .bind(title_id)
    .execute(&mut *tx)
    .await?;
    if let Some(old) = before.watchlist {
        before.listed = sqlx::query_scalar(
            "INSERT INTO watchlist (user_id, title_id, created_at, started_at, state, at_season, at_episode, at_minute, at_viewing, priority)
             SELECT w.user_id, t.id, w.created_at, CASE WHEN t.kind = o.kind THEN w.started_at END, CASE WHEN t.kind = o.kind THEN w.state END,
                CASE WHEN t.kind = o.kind THEN w.at_season END, CASE WHEN t.kind = o.kind THEN w.at_episode END, CASE WHEN t.kind = o.kind THEN w.at_minute END, w.at_viewing, w.priority
             FROM watchlist w JOIN titles o ON o.id = w.title_id JOIN titles t ON t.id = ?1 WHERE w.id = ?2 AND w.user_id = ?3
             ON CONFLICT (user_id, title_id) DO UPDATE SET deleted_at = NULL, created_at = excluded.created_at, started_at = excluded.started_at, state = excluded.state,
                at_season = excluded.at_season, at_episode = excluded.at_episode, at_minute = excluded.at_minute, at_viewing = excluded.at_viewing, priority = excluded.priority
                WHERE deleted_at IS NOT NULL
             RETURNING id",
        )
        .bind(to)
        .bind(old)
        .bind(user.id)
        .fetch_optional(&mut *tx)
        .await?;
    }
    if let (Some(position), true) = (before.favorite, kind == target.kind) {
        sqlx::query("INSERT OR IGNORE INTO favorites (user_id, title_id, position) VALUES (?, ?, ?)").bind(user.id).bind(to).bind(position).execute(&mut *tx).await?;
    }
    before.listed_years = year_list::hand_over(&mut tx, &user, &before.years, to).await?;
    priority::hand_over(&mut tx, &user, title_id, to).await?;
    top_ten::hand_over(&mut tx, &user, title_id, to).await?;
    // Ist die Zuordnung beim Import von Hand bestätigt worden, gilt ab jetzt die neue.
    sqlx::query("UPDATE import_matches SET title_id = ? WHERE user_id = ? AND title_id = ?").bind(to).bind(user.id).bind(title_id).execute(&mut *tx).await?;
    remember(&mut tx, &user, title_id, Some(to), &before).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// „Rückgängig“ für beides.
async fn restore(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<StatusCode> {
    let title_id = known(&app, kind, tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    let row: Option<(Option<i64>, String)> = sqlx::query_as("DELETE FROM corrections WHERE user_id = ? AND title_id = ? RETURNING to_title_id, before").bind(user.id).bind(title_id).fetch_optional(&mut *tx).await?;
    let (to, before) = row.ok_or(AppError::NotFound)?;
    let before: Before = serde_json::from_str(&before)?;
    for old in before.viewings {
        sqlx::query("UPDATE viewings SET title_id = ?, season = ?, source = ?, deleted_at = NULL WHERE id = ? AND user_id = ?")
            .bind(title_id)
            .bind(old.season)
            .bind(old.source)
            .bind(old.id)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE watchlist SET deleted_at = NULL WHERE id = ? AND user_id = ?").bind(before.watchlist).bind(user.id).execute(&mut *tx).await?;
    sqlx::query("UPDATE watchlist SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ?").bind(before.listed).bind(user.id).execute(&mut *tx).await?;
    if let Some(position) = before.favorite {
        sqlx::query("DELETE FROM favorites WHERE user_id = ? AND title_id = ? AND position = ?").bind(user.id).bind(to).bind(position).execute(&mut *tx).await?;
        sqlx::query("INSERT OR IGNORE INTO favorites (user_id, title_id, position) VALUES (?, ?, ?)").bind(user.id).bind(title_id).bind(position).execute(&mut *tx).await?;
    }
    year_list::take_back(&mut tx, &user, &before.years, &before.listed_years).await?;
    priority::take_back(&mut tx, &user, title_id, to).await?;
    top_ten::take_back(&mut tx, &user, title_id, to).await?;
    sqlx::query("UPDATE import_matches SET title_id = ?1 WHERE user_id = ?2 AND title_id = ?3").bind(title_id).bind(user.id).bind(to).execute(&mut *tx).await?;
    sqlx::query("UPDATE corrections SET to_title_id = ? WHERE user_id = ? AND title_id IN (SELECT value FROM json_each(?))")
        .bind(title_id)
        .bind(user.id)
        .bind(serde_json::to_string(&before.pointing_here)?)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    const HEAT: &str = "/api/titles/film/949/mine";
    const SHOW: &str = "/api/titles/serie/1396/mine";

    async fn fill(app: &Router, user: &str) {
        for (path, body) in [
            ("/api/diary", json!({ "kind": "serie", "tmdb_id": 1396, "season": 2, "watched_on": "2026-01-02", "rating": 9, "note": "toll" })),
            ("/api/diary", json!({ "kind": "serie", "tmdb_id": 1396, "watched_on": "2025-01-02" })),
            ("/api/watchlist", json!({ "kind": "serie", "tmdb_id": 1396, "state": "pausiert" })),
        ] {
            assert_eq!(call(app, user, "POST", path, Some(body)).await.0, 201);
        }
        assert_eq!(call(app, user, "PUT", "/api/favorites/serie", Some(json!({ "tmdb_ids": [1396] }))).await.0, 204);
    }

    async fn all(app: &Router, user: &str) -> [Value; 3] {
        let get = async |path: &str| call(app, user, "GET", path, None).await.1;
        [get("/api/diary").await, get("/api/watchlist").await, get("/api/favorites").await]
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("korrektur").await;
        fill(&app, "alice").await;
        let before = all(&app, "alice").await;
        let film = Some(json!({ "kind": "film", "tmdb_id": 949 }));
        assert_eq!(call(&app, "bob", "DELETE", SHOW, None).await.0, 404);
        assert_eq!(call(&app, "bob", "PUT", SHOW, film.clone()).await.0, 404);
        fill(&app, "bob").await;
        assert_eq!(call(&app, "bob", "PUT", SHOW, film).await.0, 204);
        assert_eq!(all(&app, "alice").await, before);

        assert_eq!(call(&app, "alice", "DELETE", SHOW, None).await.0, 204);
        assert_eq!(all(&app, "alice").await, [json!([]), json!([]), json!([])]);
        assert_eq!(call(&app, "bob", "POST", SHOW, None).await.0, 405);
        assert_eq!(call(&app, "bob", "POST", &format!("{SHOW}/restore"), None).await.0, 204);
        assert_eq!(all(&app, "alice").await, [json!([]), json!([]), json!([])]);
        assert_eq!(call(&app, "alice", "POST", &format!("{SHOW}/restore"), None).await.0, 204);
        assert_eq!(all(&app, "alice").await, before);
        assert_eq!(call(&app, "alice", "POST", &format!("{SHOW}/restore"), None).await.0, 404);
    }

    #[tokio::test]
    async fn richtiger_titel_behaelt_datum_sterne_und_notiz() {
        let (_, app) = app("korrektur-titel").await;
        fill(&app, "alice").await;
        let before = all(&app, "alice").await;
        assert_eq!(call(&app, "alice", "PUT", SHOW, Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await.0, 400);
        assert_eq!(call(&app, "alice", "PUT", SHOW, Some(json!({ "kind": "film", "tmdb_id": 5 }))).await.0, 404);
        assert_eq!(call(&app, "alice", "PUT", SHOW, Some(json!({ "kind": "film", "tmdb_id": 949 }))).await.0, 204);
        let [diary, watchlist, favorites] = all(&app, "alice").await;
        assert_eq!((&diary[0]["title"], &diary[0]["season"], &diary[0]["rating"], &diary[0]["note"], &diary[0]["watched_on"]), (&json!("Heat"), &Value::Null, &json!(9), &json!("toll"), &json!("2026-01-02")));
        assert_eq!(diary[1]["title"], "Heat");
        assert_eq!((&watchlist[0]["title"], &watchlist[0]["started"], &watchlist[0]["state"]), (&json!("Heat"), &json!(false), &Value::Null));
        // Ein Film kommt nicht in die Reihe der Serien.
        assert_eq!(favorites, json!([]));

        assert_eq!(call(&app, "alice", "POST", &format!("{SHOW}/restore"), None).await.0, 204);
        assert_eq!(all(&app, "alice").await, before);
    }

    #[tokio::test]
    async fn stand_geht_nur_zu_einem_titel_derselben_art_mit() {
        let (_, app) = app("korrektur-stand").await;
        call(&app, "alice", "PUT", "/api/watchlist/position", Some(json!({ "kind": "film", "tmdb_id": 949, "minute": 45 }))).await;
        assert_eq!(call(&app, "alice", "PUT", HEAT, Some(json!({ "kind": "film", "tmdb_id": 950 }))).await.0, 204);
        let first = async || all(&app, "alice").await[1][0].clone();
        assert_eq!((&first().await["title"], &first().await["at_minute"]), (&json!("Bald"), &json!(45)));
        assert_eq!(call(&app, "alice", "PUT", "/api/titles/film/950/mine", Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await.0, 204);
        assert_eq!((&first().await["started"], &first().await["at_minute"]), (&json!(false), &Value::Null));
    }

    #[tokio::test]
    async fn hin_und_zurueck_geht() {
        let (movies, app) = app("korrektur-zurueck").await;
        call(&app, "alice", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-01-02" }))).await;
        assert_eq!(call(&app, "alice", "PUT", HEAT, Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await.0, 204);
        assert_eq!(call(&app, "alice", "PUT", SHOW, Some(json!({ "kind": "film", "tmdb_id": 949 }))).await.0, 204);
        assert_eq!(all(&app, "alice").await[0][0]["title"], "Heat");
        let rules: Vec<(i64, i64)> = sqlx::query_as("SELECT f.tmdb_id, t.tmdb_id FROM corrections c JOIN titles f ON f.id = c.title_id JOIN titles t ON t.id = c.to_title_id").fetch_all(&movies.kit.db).await.unwrap();
        assert_eq!(rules, [(1396, 949)]);
    }

    /// Pflichttest für jeden Bereich, hier für „Aufräumen“.
    #[tokio::test]
    async fn aufraeumen_laesst_fremde_daten_in_ruhe() {
        let (_, app) = app("aufraeumen").await;
        fill(&app, "alice").await;
        let before = all(&app, "alice").await;
        let (tidy, undo) = (format!("{SHOW}/tidy"), format!("{SHOW}/tidy/undo"));
        let whole_show = json!({ "season": null, "watchlist": false });
        assert_eq!(call(&app, "bob", "POST", &tidy, Some(whole_show.clone())).await.0, 404);

        // Die bewertete Staffel 2, die Watchlist und der Lieblingsplatz bleiben.
        let (status, done) = call(&app, "alice", "POST", &tidy, Some(whole_show)).await;
        assert_eq!((status, &done["whole"]), (200, &json!(false)));
        let [diary, watchlist, favorites] = all(&app, "alice").await;
        assert_eq!((diary.as_array().unwrap().len(), &diary[0]["season"]), (1, &json!(2)));
        assert_eq!((&watchlist, &favorites), (&before[1], &before[2]));

        fill(&app, "bob").await;
        assert_eq!(call(&app, "bob", "POST", &undo, Some(done.clone())).await.0, 404);
        assert_eq!(all(&app, "alice").await[0], diary);
        assert_eq!(call(&app, "alice", "POST", &undo, Some(done.clone())).await.0, 204);
        assert_eq!(all(&app, "alice").await, before);
        assert_eq!(call(&app, "alice", "POST", &undo, Some(done)).await.0, 404);
    }

    #[tokio::test]
    async fn aufraeumen_merkt_vor_oder_entfernt() {
        let (movies, app) = app("aufraeumen-film").await;
        for day in ["2026-01-02", "2025-01-02"] {
            call(&app, "alice", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": day }))).await;
        }
        let before = all(&app, "alice").await;
        for watchlist in [true, false] {
            let (status, done) = call(&app, "alice", "POST", &format!("{HEAT}/tidy"), Some(json!({ "watchlist": watchlist }))).await;
            assert_eq!((status, &done["whole"]), (200, &json!(true)));
            let [diary, listed, _] = all(&app, "alice").await;
            assert_eq!((diary, listed.as_array().unwrap().len()), (json!([]), usize::from(watchlist)));
            // Vorgemerktes darf ab heute wieder über Letterboxd ins Tagebuch.
            let blocked: bool = sqlx::query_scalar("SELECT day >= date('now', 'localtime') FROM corrections").fetch_one(&movies.kit.db).await.unwrap();
            assert_eq!(blocked, !watchlist);
            assert_eq!(call(&app, "alice", "POST", &format!("{HEAT}/tidy/undo"), Some(done)).await.0, 204);
            assert_eq!(all(&app, "alice").await, before);
        }
    }
}
