//! Watchlist für ein Jahr, etwa „Watchlist 2027“: Filme und Serien, die man in dem Jahr sehen will. Vorbild ist die
//! Leseliste der Bibliothek. Erledigt ist, was in dem Jahr im Tagebuch steht.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::Serialize;
use sqlx::{Sqlite, Transaction};

use crate::{corrections, diary::found, titles, tmdb::{Kind, Title}, watchlist, Movies};

/// Damit die Liste überschaubar bleibt, wie in der Bibliothek.
const MAX: i64 = 200;

type Tx = Transaction<'static, Sqlite>;
type Key = Path<(i64, Kind, i64)>;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/year-list", get(list))
        .route("/year-list/{year}/{kind}/{tmdb_id}", put(add).delete(remove))
        .route("/year-list/{year}/{kind}/{tmdb_id}/restore", post(restore))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Item {
    /// Jahr der Liste. `year` ist das Erscheinungsjahr des Titels.
    list_year: i64,
    #[serde(flatten)]
    #[sqlx(flatten)]
    title: Title,
    /// In dem Jahr gesehen. Bei Serien zählt die ganze Serie oder die Staffel, die am Tag des Schauens die neueste war.
    done: bool,
    /// Höchste Staffel aus dem Jahr.
    season: Option<i64>,
    /// Neueste Sterne aus dem Jahr, die der ganzen Serie vor denen einer Staffel.
    rating: Option<i64>,
    /// Schaut man gerade, ohne Pausiertes und Abgebrochenes.
    started: bool,
}

/// Alle Jahre auf einmal, damit auch der Wechsel offline geht. In der Reihenfolge, in der die Titel dazukamen.
async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Item>>> {
    let rows = sqlx::query_as(
        "WITH seen AS (SELECT v.*, CAST(substr(v.watched_on, 1, 4) AS INTEGER) AS in_year FROM viewings v WHERE v.user_id = ?1 AND v.deleted_at IS NULL)
         SELECT y.year AS list_year, t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime, t.genres,
            EXISTS (SELECT 1 FROM seen s WHERE s.title_id = t.id AND s.in_year = y.year AND (s.season IS NULL
                OR s.season >= COALESCE((SELECT MAX(season) FROM title_seasons WHERE title_id = t.id AND air_date <= s.watched_on), t.seasons, s.season + 1))) AS done,
            (SELECT MAX(s.season) FROM seen s WHERE s.title_id = t.id AND s.in_year = y.year) AS season,
            (SELECT s.rating FROM seen s WHERE s.title_id = t.id AND s.in_year = y.year AND s.rating IS NOT NULL
                ORDER BY s.season IS NULL DESC, s.watched_on DESC, s.id DESC LIMIT 1) AS rating,
            EXISTS (SELECT 1 FROM watchlist w WHERE w.user_id = ?1 AND w.title_id = t.id AND w.deleted_at IS NULL AND w.started_at IS NOT NULL AND w.state IS NULL) AS started
         FROM year_list y JOIN titles t ON t.id = y.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = y.user_id
         WHERE y.user_id = ?1 AND y.deleted_at IS NULL ORDER BY y.year, y.added_at, y.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

/// Was noch nirgends steht, kommt auch auf die normale Watchlist. Deren Zeile geht für „Rückgängig“ mit zurück.
async fn add(State(app): State<Movies>, user: CurrentUser, Path((year, kind, tmdb_id)): Key) -> AppResult<Json<serde_json::Value>> {
    if !(2000..=2100).contains(&year) {
        return Err(AppError::bad("Für dieses Jahr gibt es keine Watchlist."));
    }
    let title_id = titles::title_id(&app, &user, kind, tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    let others: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM year_list WHERE user_id = ? AND year = ? AND title_id != ? AND deleted_at IS NULL").bind(user.id).bind(year).bind(title_id).fetch_one(&mut *tx).await?;
    if others >= MAX {
        return Err(AppError::bad("Die Liste ist voll, höchstens 200 Titel."));
    }
    corrections::forget_removal(&mut tx, &user, title_id).await?;
    sqlx::query(
        "INSERT INTO year_list (user_id, year, title_id) VALUES (?, ?, ?)
         ON CONFLICT (user_id, year, title_id) DO UPDATE SET added_at = excluded.added_at, deleted_at = NULL WHERE deleted_at IS NOT NULL",
    )
    .bind(user.id)
    .bind(year)
    .bind(title_id)
    .execute(&mut *tx)
    .await?;
    let seen: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM viewings WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL)").bind(user.id).bind(title_id).fetch_one(&mut *tx).await?;
    let listed = if seen { None } else { watchlist::put_on(&mut tx, &user, title_id).await? };
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "watchlist_id": listed })))
}

async fn remove(State(app): State<Movies>, user: CurrentUser, Path((year, kind, tmdb_id)): Key) -> AppResult<StatusCode> {
    let done = sqlx::query(
        "UPDATE year_list SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE user_id = ? AND year = ? AND deleted_at IS NULL AND title_id = (SELECT id FROM titles WHERE kind = ? AND tmdb_id = ?)",
    )
    .bind(user.id)
    .bind(year)
    .bind(kind)
    .bind(tmdb_id)
    .execute(&app.kit.db)
    .await?;
    found(done.rows_affected())
}

/// „Rückgängig“ nach dem Entfernen. Der Titel steht wieder an seinem alten Platz.
async fn restore(State(app): State<Movies>, user: CurrentUser, Path((year, kind, tmdb_id)): Key) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE year_list SET deleted_at = NULL WHERE user_id = ? AND year = ? AND title_id = (SELECT id FROM titles WHERE kind = ? AND tmdb_id = ?)")
        .bind(user.id)
        .bind(year)
        .bind(kind)
        .bind(tmdb_id)
        .execute(&app.kit.db)
        .await?;
    found(done.rows_affected())
}

/// Jahre, für die der Titel vorgemerkt ist, für seine Seite.
pub async fn years_of(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<Vec<i64>> {
    let years = sqlx::query_scalar("SELECT y.year FROM year_list y JOIN titles t ON t.id = y.title_id WHERE y.user_id = ? AND y.deleted_at IS NULL AND t.kind = ? AND t.tmdb_id = ? ORDER BY y.year")
        .bind(user.id)
        .bind(kind)
        .bind(tmdb_id)
        .fetch_all(&app.kit.db)
        .await?;
    Ok(years)
}

/// Nimmt den Titel von allen Jahren und gibt die Zeilen für „Rückgängig“ zurück.
pub async fn take_off(tx: &mut Tx, user: &CurrentUser, title_id: i64) -> AppResult<Vec<i64>> {
    let rows = sqlx::query_scalar("UPDATE year_list SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL RETURNING id")
        .bind(user.id)
        .bind(title_id)
        .fetch_all(&mut **tx)
        .await?;
    Ok(rows)
}

/// „Falscher Titel?“: Der richtige steht für dieselben Jahre da. Gibt nur die Zeilen zurück, die es nicht schon gab.
pub async fn hand_over(tx: &mut Tx, user: &CurrentUser, rows: &[i64], to: i64) -> AppResult<Vec<i64>> {
    let new = sqlx::query_scalar(
        "INSERT INTO year_list (user_id, year, title_id, added_at) SELECT user_id, year, ?, added_at FROM year_list WHERE user_id = ? AND id IN (SELECT value FROM json_each(?))
         ON CONFLICT (user_id, year, title_id) DO UPDATE SET added_at = excluded.added_at, deleted_at = NULL WHERE deleted_at IS NOT NULL
         RETURNING id",
    )
    .bind(to)
    .bind(user.id)
    .bind(serde_json::to_string(rows)?)
    .fetch_all(&mut **tx)
    .await?;
    Ok(new)
}

/// „Rückgängig“ für beides: old kommt zurück, was der richtige Titel dafür bekam, verschwindet.
pub async fn take_back(tx: &mut Tx, user: &CurrentUser, old: &[i64], new: &[i64]) -> AppResult<()> {
    sqlx::query("UPDATE year_list SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE user_id = ? AND id IN (SELECT value FROM json_each(?))").bind(user.id).bind(serde_json::to_string(new)?).execute(&mut **tx).await?;
    sqlx::query("UPDATE year_list SET deleted_at = NULL WHERE user_id = ? AND id IN (SELECT value FROM json_each(?))").bind(user.id).bind(serde_json::to_string(old)?).execute(&mut **tx).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::{testing::app, titles::refresh_old};

    const HEAT: &str = "/api/year-list/2027/film/949";
    const SHOW: &str = "/api/year-list/2027/serie/1396";

    async fn send(app: &Router, user: &str, method: &str, path: &str) -> u16 {
        call(app, user, method, path, None).await.0
    }

    async fn list(app: &Router, user: &str) -> Vec<Value> {
        call(app, user, "GET", "/api/year-list", None).await.1.as_array().unwrap().clone()
    }

    async fn places(app: &Router, user: &str) -> Vec<(i64, i64)> {
        list(app, user).await.iter().map(|i| (i["list_year"].as_i64().unwrap(), i["tmdb_id"].as_i64().unwrap())).collect()
    }

    async fn log(app: &Router, user: &str, kind: &str, tmdb_id: i64, season: Option<i64>, day: &str) -> Value {
        let body = json!({ "kind": kind, "tmdb_id": tmdb_id, "season": season, "watched_on": day, "rating": 8 });
        let (status, saved) = call(app, user, "POST", "/api/diary", Some(body)).await;
        assert_eq!(status, 201);
        saved["id"].clone()
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("jahresliste").await;
        assert_eq!(send(&app, "alice", "PUT", HEAT).await, 200);
        assert!(list(&app, "bob").await.is_empty());
        assert_eq!(call(&app, "bob", "GET", "/api/titles/film/949", None).await.1["list_years"], json!([]));
        assert_eq!(call(&app, "bob", "GET", "/api/watchlist", None).await.1, json!([]));
        assert_eq!(send(&app, "bob", "DELETE", HEAT).await, 404);
        assert_eq!(send(&app, "alice", "DELETE", HEAT).await, 204);
        assert_eq!(send(&app, "bob", "POST", &format!("{HEAT}/restore")).await, 404);
        assert_eq!(send(&app, "alice", "POST", &format!("{HEAT}/restore")).await, 204);

        // Was Bob sieht, zählt nicht für Alice.
        assert_eq!(send(&app, "bob", "PUT", "/api/year-list/2026/film/949").await, 200);
        assert_eq!(send(&app, "alice", "PUT", "/api/year-list/2026/film/949").await, 200);
        log(&app, "bob", "film", 949, None, "2026-01-02").await;
        assert_eq!((&list(&app, "bob").await[0]["done"], &list(&app, "alice").await[0]["done"]), (&json!(true), &json!(false)));
        assert_eq!(call(&app, "alice", "GET", "/api/titles/film/949", None).await.1["list_years"], json!([2026, 2027]));
    }

    #[tokio::test]
    async fn reihenfolge_bleibt_und_neues_kommt_auf_die_watchlist() {
        let (_, app) = app("jahresliste-reihe").await;
        let (_, first) = call(&app, "alice", "PUT", SHOW, None).await;
        assert!(first["watchlist_id"].is_i64());
        assert_eq!(call(&app, "alice", "PUT", SHOW, None).await.1["watchlist_id"], Value::Null);
        send(&app, "alice", "PUT", HEAT).await;
        send(&app, "alice", "DELETE", SHOW).await;
        assert_eq!(places(&app, "alice").await, [(2027, 949)]);
        send(&app, "alice", "POST", &format!("{SHOW}/restore")).await;
        assert_eq!(places(&app, "alice").await, [(2027, 1396), (2027, 949)]);
        // Auch wer den Titel vorher von der Watchlist nimmt, behält den Plan für das Jahr.
        let id = &first["watchlist_id"];
        assert_eq!(send(&app, "alice", "DELETE", &format!("/api/watchlist/{id}")).await, 204);
        assert_eq!(places(&app, "alice").await.len(), 2);

        // Schon Gesehenes bleibt gesehen.
        log(&app, "alice", "film", 950, None, "2026-01-02").await;
        assert_eq!(call(&app, "alice", "PUT", "/api/year-list/2027/film/950", None).await.1["watchlist_id"], Value::Null);
        assert_eq!(send(&app, "alice", "PUT", "/api/year-list/1999/film/949").await, 400);
        assert_eq!(send(&app, "alice", "PUT", "/api/year-list/2027/film/5").await, 404);
    }

    #[tokio::test]
    async fn erledigt_ist_nur_was_in_dem_jahr_gesehen_ist() {
        let (_, app) = app("jahresliste-erledigt").await;
        for path in ["/api/year-list/2026/film/949", HEAT, "/api/year-list/2026/serie/1396"] {
            assert_eq!(send(&app, "alice", "PUT", path).await, 200);
        }
        let done = async || list(&app, "alice").await.iter().map(|i| i["done"].as_bool().unwrap()).collect::<Vec<_>>();
        let id = log(&app, "alice", "film", 949, None, "2026-01-02").await;
        assert_eq!(done().await, [true, false, false]);
        assert_eq!(list(&app, "alice").await[0]["rating"], 8);
        send(&app, "alice", "DELETE", &format!("/api/diary/{id}")).await;
        assert_eq!(done().await, [false, false, false]);

        // Bei Serien reicht eine ältere Staffel nicht, die neueste schon.
        log(&app, "alice", "serie", 1396, Some(2), "2026-01-02").await;
        assert_eq!((done().await[1], &list(&app, "alice").await[1]["season"]), (false, &json!(2)));
        let last = log(&app, "alice", "serie", 1396, Some(5), "2026-01-03").await;
        assert!(done().await[1]);
        send(&app, "alice", "DELETE", &format!("/api/diary/{last}")).await;
        log(&app, "alice", "serie", 1396, None, "2026-01-03").await;
        assert!(done().await[1]);
    }

    #[tokio::test]
    async fn korrektur_und_entfernen_nehmen_die_liste_mit() {
        let (movies, app) = app("jahresliste-korrektur").await;
        let mine = "/api/titles/film/949/mine";
        let restore = format!("{mine}/restore");
        send(&app, "alice", "PUT", HEAT).await;
        send(&app, "bob", "PUT", HEAT).await;
        let right = Some(json!({ "kind": "film", "tmdb_id": 950 }));
        assert_eq!(call(&app, "alice", "PUT", mine, right.clone()).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2027, 950)]);
        assert_eq!(send(&app, "alice", "POST", &restore).await, 204);
        assert_eq!(places(&app, "alice").await, [(2027, 949)]);

        // Steht der richtige schon da, bleibt er auch nach „Rückgängig“.
        send(&app, "alice", "PUT", "/api/year-list/2027/film/950").await;
        assert_eq!(call(&app, "alice", "PUT", mine, right).await.0, 204);
        assert_eq!(places(&app, "alice").await, [(2027, 950)]);
        assert_eq!(send(&app, "alice", "POST", &restore).await, 204);
        assert_eq!(places(&app, "alice").await, [(2027, 949), (2027, 950)]);

        assert_eq!(send(&app, "alice", "DELETE", mine).await, 204);
        assert_eq!(places(&app, "alice").await, [(2027, 950)]);
        assert_eq!(send(&app, "alice", "POST", &restore).await, 204);
        assert_eq!(places(&app, "alice").await, [(2027, 949), (2027, 950)]);
        assert_eq!(places(&app, "bob").await, [(2027, 949)]);

        // Das Aufräumen alter Titel lässt stehen, was nur noch auf der Jahresliste steht.
        sqlx::query("DELETE FROM watchlist").execute(&movies.kit.db).await.unwrap();
        sqlx::query("UPDATE titles SET fetched_at = '2020-01-01T00:00:00Z'").execute(&movies.kit.db).await.unwrap();
        refresh_old(&movies).await.unwrap();
        assert_eq!(places(&app, "alice").await.len(), 2);
    }
}
