//! Filmreihen: welcher Teil neu erschienen ist, seit ein Nutzer mit der Reihe angefangen hat.
//! Die Reihen gehören allen, gesehen und ausgeblendet ist nur beim Nutzer.

use std::time::Duration;

use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::Serialize;
use tokio::task::JoinSet;

use crate::{
    tmdb::{Kind, Saga},
    Movies,
};

/// Neue Teile sollen bald auffallen, und TMDB soll davon wenig merken.
const MAX_AGE: &str = "-7 days";
const BREATH: Duration = Duration::from_millis(100);
const GIVE_UP_AFTER: u32 = 5;
/// So viele noch unbekannte Reihen holt ein Aufruf höchstens. Den Rest holt das tägliche Auffrischen.
const AT_ONCE: i64 = 8;

#[derive(Serialize, sqlx::FromRow)]
pub struct NewFilm {
    kind: Kind,
    tmdb_id: i64,
    title: String,
    year: i64,
    poster: Option<String>,
    saga: String,
    part: i64,
    air_date: String,
}

/// Erschienen, nachdem der Nutzer den ersten Film der Reihe gesehen hat, und weder gesehen noch vorgemerkt.
/// Ältere Teile sind keine Neuigkeit, genau wie bei Staffeln.
pub async fn new_films(app: &Movies, user: &CurrentUser) -> AppResult<Vec<NewFilm>> {
    Ok(sqlx::query_as(
        "WITH mine AS (
            SELECT t.saga_id, MIN(v.seen_by) AS since FROM viewings v JOIN titles t ON t.id = v.title_id
            WHERE v.user_id = ?1 AND v.deleted_at IS NULL AND t.kind = 'film' AND t.saga_id > 0 GROUP BY t.saga_id)
         SELECT 'film' AS kind, f.tmdb_id, f.title, CAST(strftime('%Y', f.day) AS INTEGER) AS year, COALESCE(p.path, f.poster) AS poster, s.name AS saga, f.part, f.day AS air_date
         FROM mine m JOIN sagas s ON s.id = m.saga_id JOIN saga_films f ON f.saga_id = s.id
         LEFT JOIN titles t ON t.kind = 'film' AND t.tmdb_id = f.tmdb_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = ?1
         WHERE f.day > m.since AND f.day <= date('now', 'localtime')
            AND NOT EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM dismissals d WHERE d.user_id = ?1 AND d.source = 'staffel' AND d.kind = 'film' AND d.tmdb_id = f.tmdb_id)
         GROUP BY f.tmdb_id ORDER BY f.day DESC, f.tmdb_id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?)
}

/// Holt Reihen, von denen der Nutzer gerade erst etwas eingetragen hat. Ohne TMDB kommen sie später dazu.
pub async fn fetch_missing(app: &Movies, user: &CurrentUser) -> AppResult<()> {
    let missing: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT t.saga_id FROM titles t JOIN viewings v ON v.title_id = t.id
         WHERE v.user_id = ? AND v.deleted_at IS NULL AND t.saga_id > 0 AND NOT EXISTS (SELECT 1 FROM sagas s WHERE s.id = t.saga_id) LIMIT ?",
    )
    .bind(user.id)
    .bind(AT_ONCE)
    .fetch_all(&app.kit.db)
    .await?;
    let mut tasks = JoinSet::new();
    for id in missing {
        let app = app.clone();
        tasks.spawn(async move { fetch(&app, id).await });
    }
    while let Some(done) = tasks.join_next().await {
        match done? {
            Ok(()) | Err(AppError::Upstream(_)) => {}
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

/// Vergisst Reihen, von denen niemand mehr etwas gesehen hat, und holt alte neu.
pub async fn refresh(app: &Movies) -> AppResult<()> {
    sqlx::query("DELETE FROM sagas WHERE NOT EXISTS (SELECT 1 FROM titles t JOIN viewings v ON v.title_id = t.id WHERE t.saga_id = sagas.id AND v.deleted_at IS NULL)")
        .execute(&app.kit.db)
        .await?;
    let old: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT t.saga_id FROM titles t JOIN viewings v ON v.title_id = t.id WHERE v.deleted_at IS NULL AND t.saga_id > 0
            AND NOT EXISTS (SELECT 1 FROM sagas s WHERE s.id = t.saga_id AND s.fetched_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?))",
    )
    .bind(MAX_AGE)
    .fetch_all(&app.kit.db)
    .await?;
    let mut failed = 0;
    for id in old {
        tokio::time::sleep(BREATH).await;
        match fetch(app, id).await {
            Ok(()) => failed = 0,
            Err(AppError::Upstream(_)) => failed += 1,
            Err(err) => return Err(err),
        }
        if failed == GIVE_UP_AFTER {
            break;
        }
    }
    Ok(())
}

async fn fetch(app: &Movies, id: i64) -> AppResult<()> {
    let saga = match app.tmdb.saga(id).await {
        Ok(saga) => saga,
        // Bei TMDB gelöscht: leer merken, sonst fragt jeder Aufruf wieder.
        Err(AppError::NotFound) => Saga { name: String::new(), films: vec![] },
        Err(err) => return Err(err),
    };
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM sagas WHERE id = ?").bind(id).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO sagas (id, name) VALUES (?, ?)").bind(id).bind(saga.name).execute(&mut *tx).await?;
    // date() macht aus einem unlesbaren Datum ein leeres, das fällt weg.
    sqlx::query(
        "INSERT OR IGNORE INTO saga_films (saga_id, tmdb_id, part, title, poster, day)
         SELECT ?1, value ->> 'tmdb_id', key + 1, value ->> 'title', value ->> 'poster', date(value ->> 'day') FROM json_each(?2) WHERE date(value ->> 'day') IS NOT NULL",
    )
    .bind(id)
    .bind(serde_json::to_string(&saga.films)?)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use super::refresh;
    use crate::testing::{app, app_with, UNREACHABLE};

    async fn log(app: &Router, user: &str, tmdb_id: i64, day: &str) {
        assert_eq!(call(app, user, "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": tmdb_id, "watched_on": day }))).await.0, 201);
    }

    async fn parts(app: &Router, user: &str) -> Vec<(i64, i64)> {
        let (status, found) = call(app, user, "GET", "/api/discover/new", None).await;
        assert_eq!(status, 200);
        found["films"].as_array().unwrap().iter().map(|f| (f["tmdb_id"].as_i64().unwrap(), f["part"].as_i64().unwrap())).collect()
    }

    /// Die Reihe im Test: Heat von 1995, Teil 2 von 2021, Teil 3 erst 2999, dazu einer ohne Datum.
    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn neuer_teil_nur_wer_die_reihe_kennt() {
        let (_, app) = app("reihen").await;
        assert!(parts(&app, "alice").await.is_empty());
        log(&app, "alice", 949, "2020-01-01").await;
        assert_eq!(parts(&app, "alice").await, [(951, 2)]);
        let found = call(&app, "alice", "GET", "/api/news", None).await.1;
        assert_eq!((&found["films"][0]["title"], &found["films"][0]["saga"], &found["films"][0]["air_date"]), (&json!("Heat 2"), &json!("Heat"), &json!("2021-05-01")));
        assert!(parts(&app, "bob").await.is_empty());
        // Erst nach Teil 2 angefangen: nichts Neues.
        log(&app, "bob", 949, "2022-01-01").await;
        assert!(parts(&app, "bob").await.is_empty());

        let hide = json!({ "source": "teil", "kind": "film", "tmdb_id": 951 });
        assert_eq!(call(&app, "bob", "POST", "/api/news/dismiss", Some(hide.clone())).await.0, 201);
        assert_eq!(parts(&app, "alice").await.len(), 1);
        let (status, gone) = call(&app, "alice", "POST", "/api/news/dismiss", Some(hide)).await;
        assert_eq!(status, 201);
        assert!(parts(&app, "alice").await.is_empty());
        call(&app, "alice", "POST", "/api/news/restore", Some(gone)).await;
        assert_eq!(parts(&app, "alice").await.len(), 1);

        // Vorgemerkt ist bekannt, gesehen erst recht.
        let (_, listed) = call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 951 }))).await;
        assert!(parts(&app, "alice").await.is_empty());
        call(&app, "alice", "DELETE", &format!("/api/watchlist/{}", listed["id"]), None).await;
        assert_eq!(parts(&app, "alice").await.len(), 1);
        log(&app, "alice", 951, "2023-01-01").await;
        assert!(parts(&app, "alice").await.is_empty());
    }

    #[tokio::test]
    async fn auffrischen_holt_reihen_und_raeumt_auf() {
        let (movies, app) = app("reihen-auffrischen").await;
        log(&app, "alice", 949, "2020-01-01").await;
        // So sieht ein Film aus, der vor diesem Update gespeichert wurde.
        sqlx::query("UPDATE titles SET saga_id = NULL").execute(&movies.kit.db).await.unwrap();
        assert!(parts(&app, "alice").await.is_empty());
        assert_eq!(crate::titles::refresh_old(&movies).await.unwrap(), 1);
        refresh(&movies).await.unwrap();
        let count = async || sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM saga_films").fetch_one(&movies.kit.db).await.unwrap();
        assert_eq!(count().await, 3);
        sqlx::query("UPDATE viewings SET deleted_at = '2026-01-01T00:00:00Z'").execute(&movies.kit.db).await.unwrap();
        refresh(&movies).await.unwrap();
        assert_eq!(count().await, 0);
    }

    #[tokio::test]
    async fn ohne_tmdb_bleibt_die_kachel_lesbar() {
        let (movies, app) = app_with("reihen-ausfall", UNREACHABLE.into()).await;
        call(&app, "alice", "GET", "/api/news", None).await;
        sqlx::query("INSERT INTO titles (kind, tmdb_id, title, original_title, saga_id) VALUES ('film', 949, 'Heat', 'Heat', 10)").execute(&movies.kit.db).await.unwrap();
        sqlx::query("INSERT INTO viewings (user_id, title_id, watched_on) SELECT u.id, t.id, '2020-01-01' FROM users u, titles t").execute(&movies.kit.db).await.unwrap();
        assert_eq!(call(&app, "alice", "GET", "/api/discover/new", None).await, (200, json!({ "seasons": [], "films": Value::Array(vec![]) })));
    }

    /// Nachgetragenes ohne Tag macht nicht jeden späteren Teil zur Neuigkeit.
    #[tokio::test]
    async fn nachgetragenes_meldet_keine_alten_teile() {
        let (_, app) = app("reihen-nachgetragen").await;
        for day in ["", "2021"] {
            log(&app, "alice", 949, day).await;
            assert!(parts(&app, "alice").await.is_empty(), "{day}");
        }
        log(&app, "alice", 949, "2020").await;
        assert_eq!(parts(&app, "alice").await, [(951, 2)]);
    }
}
