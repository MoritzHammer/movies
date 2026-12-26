//! „Bei deinem IPTV“: was der Anbieter an Filmen und Serien hat. Movies spielt nichts ab, es gleicht nur Titel ab.
//! Das Konto erlaubt eine Verbindung gleichzeitig, deshalb einmal am Tag und eine Liste nach der anderen.

mod client;
mod names;

use std::{collections::HashSet, time::Duration};

use axum::{extract::State, routing::get, Json, Router};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::Serialize;

use crate::{tmdb::Kind, Movies};
pub use client::Xtream;

/// Unter dieser Nummer steht IPTV bei „Meine Dienste“. TMDB zählt ab 1.
pub const SERVICE: i64 = 0;
pub const NAME: &str = "IPTV";
const BATCH: usize = 5000;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/iptv", get(state)).with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Status {
    fetched_at: Option<String>,
    films: i64,
    shows: i64,
    problem: Option<String>,
}

/// Stand der Titellisten. Leer heißt: nicht eingerichtet.
async fn state(State(app): State<Movies>, _: CurrentUser) -> AppResult<Json<Option<Status>>> {
    if app.iptv.is_none() {
        return Ok(Json(None));
    }
    let known = sqlx::query_as("SELECT fetched_at, films, shows, problem FROM iptv_state").fetch_optional(&app.kit.db).await?;
    Ok(Json(Some(known.unwrap_or(Status { fetched_at: None, films: 0, shows: 0, problem: None }))))
}

/// Ein Titel, zu dem gefragt wird.
#[derive(sqlx::FromRow)]
pub struct Wanted {
    pub kind: Kind,
    pub tmdb_id: i64,
    pub title: String,
    pub original_title: String,
    pub year: Option<i64>,
}

/// Hat der Nutzer IPTV unter seinen Diensten?
async fn chosen(app: &Movies, user: &CurrentUser) -> AppResult<bool> {
    if app.iptv.is_none() {
        return Ok(false);
    }
    Ok(sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM services WHERE user_id = ? AND provider_id = ?)").bind(user.id).bind(SERVICE).fetch_one(&app.kit.db).await?)
}

/// Welche dieser Titel der Anbieter hat. Nennt er die TMDB-Nummer, zählt nur sie. Sonst gilt der deutsche oder der
/// Originaltitel mit dem Jahr, auf eines genau. Bei Serien kann dort auch das Jahr einer späteren Staffel stehen.
/// Fehlt das Jahr beim Anbieter, genügt der Name.
pub async fn available(app: &Movies, user: &CurrentUser, wanted: &[Wanted]) -> AppResult<HashSet<(Kind, i64)>> {
    if wanted.is_empty() || !chosen(app, user).await? {
        return Ok(HashSet::new());
    }
    let names = |w: &Wanted| {
        let mut names = vec![names::plain(&w.title), names::plain(&w.original_title)];
        names.retain(|n| !n.is_empty());
        names
    };
    let list: Vec<_> = wanted.iter().map(|w| serde_json::json!({ "kind": w.kind, "id": w.tmdb_id, "year": w.year, "names": names(w) })).collect();
    let found: Vec<(Kind, i64)> = sqlx::query_as(
        "SELECT w.value ->> 'kind', w.value ->> 'id' FROM json_each(?) w
         WHERE EXISTS (SELECT 1 FROM iptv_titles i WHERE i.kind = w.value ->> 'kind' AND i.tmdb_id = w.value ->> 'id' AND i.tmdb_id > 0)
            OR EXISTS (SELECT 1 FROM json_each(w.value, '$.names') n JOIN iptv_titles i ON i.kind = w.value ->> 'kind' AND i.name = n.value
                WHERE i.tmdb_id = 0 AND (i.year = 0 OR w.value ->> 'year' IS NULL
                    OR (i.year >= (w.value ->> 'year') - 1 AND (i.kind = 'serie' OR i.year <= (w.value ->> 'year') + 1))))",
    )
    .bind(serde_json::to_string(&list)?)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(found.into_iter().collect())
}

/// Sieht stündlich nach, ob es wieder so weit ist. So löst ein Neustart keinen zusätzlichen Abruf aus.
/// Nach einem Fehler sechs Stunden Pause, außer beim Start: Dann sind vielleicht gerade die Zugangsdaten berichtigt.
pub async fn refresh_daily(app: Movies) {
    let mut hour = tokio::time::interval(Duration::from_secs(60 * 60));
    let mut pause = "-0 hours";
    loop {
        hour.tick().await;
        if let Err(err) = refresh(&app, pause).await {
            tracing::warn!(error = ?err, "refreshing iptv titles failed");
        }
        pause = "-6 hours";
    }
}

async fn refresh(app: &Movies, pause: &str) -> AppResult<()> {
    let Some(iptv) = &app.iptv else { return Ok(()) };
    let rest: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM iptv_state WHERE (problem IS NULL AND fetched_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-23 hours'))
            OR (problem IS NOT NULL AND tried_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?)))",
    )
    .bind(pause)
    .fetch_one(&app.kit.db)
    .await?;
    if rest {
        return Ok(());
    }
    match fetch(iptv).await {
        Ok((films, shows)) => {
            tracing::info!(films = films.count, shows = shows.count, "iptv titles fetched");
            store(app, films, shows).await
        }
        // Die alten Listen gelten weiter.
        Err(AppError::Upstream(problem)) => {
            sqlx::query(
                "INSERT INTO iptv_state (id, tried_at, problem) VALUES (1, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), ?)
                 ON CONFLICT (id) DO UPDATE SET tried_at = excluded.tried_at, problem = excluded.problem",
            )
            .bind(problem)
            .execute(&app.kit.db)
            .await?;
            Ok(())
        }
        Err(err) => Err(err),
    }
}

async fn fetch(iptv: &Xtream) -> AppResult<(client::List, client::List)> {
    let films = iptv.list(Kind::Film).await?;
    let shows = iptv.list(Kind::Serie).await?;
    if films.count + shows.count == 0 {
        return Err(AppError::Upstream("Der IPTV-Anbieter nennt weder Filme noch Serien.".into()));
    }
    Ok((films, shows))
}

async fn store(app: &Movies, films: client::List, shows: client::List) -> AppResult<()> {
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM iptv_titles").execute(&mut *tx).await?;
    for (kind, list) in [(Kind::Film, &films), (Kind::Serie, &shows)] {
        for batch in list.rows.chunks(BATCH) {
            sqlx::query("INSERT OR IGNORE INTO iptv_titles (kind, name, year, tmdb_id) SELECT ?, value ->> 0, value ->> 1, value ->> 2 FROM json_each(?)")
                .bind(kind)
                .bind(serde_json::to_string(batch)?)
                .execute(&mut *tx)
                .await?;
        }
    }
    sqlx::query(
        "INSERT INTO iptv_state (id, tried_at, fetched_at, films, shows) VALUES (1, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), ?, ?)
         ON CONFLICT (id) DO UPDATE SET tried_at = excluded.tried_at, fetched_at = excluded.fetched_at, films = excluded.films, shows = excluded.shows, problem = NULL",
    )
    .bind(films.count as i64)
    .bind(shows.count as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{http::StatusCode, Router};
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use super::*;
    use crate::testing::{app_with_iptv, fake_xtream, UNREACHABLE};

    async fn show(app: &Router, user: &str, path: &str) -> Value {
        let (status, found) = call(app, user, "GET", path, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        found
    }

    async fn choose(app: &Router, user: &str, ids: &[i64]) {
        assert_eq!(call(app, user, "PUT", "/api/streaming/services", Some(json!({ "ids": ids }))).await.0, 204);
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (movies, app) = app_with_iptv("iptv", &fake_xtream().await, "geheim").await;
        refresh(&movies, "-6 hours").await.unwrap();
        for (kind, id) in [("film", 949), ("serie", 1396)] {
            call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": kind, "tmdb_id": id }))).await;
        }
        assert_eq!(show(&app, "alice", "/api/streaming/services").await[0], json!({ "name": "IPTV", "logo": null, "ids": [0], "chosen": false }));
        assert_eq!(show(&app, "alice", "/api/titles/film/949").await["iptv"], false);
        choose(&app, "alice", &[0, 8]).await;
        let found = show(&app, "alice", "/api/streaming").await;
        let services = json!([{ "name": "Netflix", "logo": "/n.jpg" }, { "name": "IPTV", "logo": null }]);
        assert!(found["titles"].as_array().unwrap().contains(&json!({ "kind": "film", "tmdb_id": 949, "services": services })), "{found}");
        assert!(found["titles"].as_array().unwrap().contains(&json!({ "kind": "serie", "tmdb_id": 1396, "services": [{ "name": "IPTV", "logo": null }] })), "{found}");
        assert_eq!(show(&app, "alice", "/api/titles/film/949").await["iptv"], true);

        assert_eq!(show(&app, "bob", "/api/titles/film/949").await["iptv"], false);
        choose(&app, "bob", &[0]).await;
        assert_eq!(show(&app, "bob", "/api/streaming").await["titles"], json!([]));

        let status = show(&app, "bob", "/api/iptv").await;
        assert_eq!((&status["films"], &status["shows"], &status["problem"]), (&json!(5), &json!(2), &Value::Null));
        assert!(!status.to_string().contains("geheim"));
    }

    #[tokio::test]
    async fn abgleich_ueber_nummer_oder_name_und_jahr() {
        let (movies, app) = app_with_iptv("iptv-abgleich", &fake_xtream().await, "geheim").await;
        choose(&app, "alice", &[0]).await;
        refresh(&movies, "-6 hours").await.unwrap();
        let user = CurrentUser { id: sqlx::query_scalar("SELECT id FROM users").fetch_one(&movies.kit.db).await.unwrap(), username: "alice".into(), display_name: None };
        for (kind, tmdb_id, title, original, year, expected) in [
            (Kind::Film, 949, "Heat", "Heat", Some(1995), true),
            (Kind::Film, 11690, "Heat", "Heat", Some(1986), false),
            (Kind::Film, 603, "Matrix", "The Matrix", Some(1999), true),
            (Kind::Film, 604, "Matrix", "The Matrix", Some(1999), false), // Dort steht eine andere Nummer.
            (Kind::Film, 582, "Das Leben der Anderen", "Das Leben der Anderen", Some(2006), true), // ohne Jahr
            (Kind::Film, 194, "Die fabelhafte Welt der Amélie", "Le Fabuleux Destin d'Amélie Poulain", Some(2001), true),
            (Kind::Serie, 1396, "Breaking Bad", "Breaking Bad", Some(2008), true), // Jahr der letzten Staffel
            (Kind::Film, 1396, "Breaking Bad", "Breaking Bad", Some(2008), false),
            (Kind::Serie, 1, "東京", "東京", None, false),
        ] {
            let wanted = [Wanted { kind, tmdb_id, title: title.into(), original_title: original.into(), year }];
            assert_eq!(!available(&movies, &user, &wanted).await.unwrap().is_empty(), expected, "{title} {year:?}");
        }
    }

    #[tokio::test]
    async fn fehler_werden_gemeldet_und_alte_listen_bleiben() {
        let (movies, app) = app_with_iptv("iptv-fehler", &fake_xtream().await, "geheim").await;
        refresh(&movies, "-6 hours").await.unwrap();
        let mut broken = movies.clone();
        for (base, password, expected) in [(fake_xtream().await, "falsch", "Zugangsdaten"), (UNREACHABLE.into(), "geheim", "nicht erreichbar"), (fake_xtream().await, "kaputt", "nicht lesen"), (fake_xtream().await, "leer", "weder Filme")] {
            sqlx::query("UPDATE iptv_state SET fetched_at = '2020-01-01T00:00:00Z', problem = NULL").execute(&movies.kit.db).await.unwrap();
            broken.iptv = Some(Arc::new(Xtream::new(&base, "moritz".into(), password.into()).unwrap()));
            refresh(&broken, "-6 hours").await.unwrap();
            let status = show(&app, "alice", "/api/iptv").await;
            assert!(status["problem"].as_str().unwrap().contains(expected), "{status}");
            assert!(!status.to_string().contains(password) && !status.to_string().contains("http"), "{status}");
        }
        assert!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM iptv_titles").fetch_one(&movies.kit.db).await.unwrap() > 0);

        // Nach einem Fehler erst einmal Ruhe, beim nächsten Start gleich noch einmal.
        refresh(&movies, "-6 hours").await.unwrap();
        assert!(show(&app, "alice", "/api/iptv").await["problem"].is_string());
        sqlx::query("UPDATE iptv_state SET tried_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 minute')").execute(&movies.kit.db).await.unwrap();
        refresh(&movies, "-0 hours").await.unwrap();
        assert_eq!(show(&app, "alice", "/api/iptv").await["problem"], Value::Null);
    }

    #[tokio::test]
    async fn ohne_einrichtung_gibt_es_nichts() {
        let (movies, app) = crate::testing::app("iptv-aus").await;
        refresh(&movies, "-0 hours").await.unwrap();
        choose(&app, "alice", &[0]).await;
        assert_eq!(show(&app, "alice", "/api/iptv").await, Value::Null);
        assert_eq!(show(&app, "alice", "/api/titles/film/949").await["iptv"], false);
        assert_ne!(show(&app, "alice", "/api/streaming/services").await[0]["name"], "IPTV");
    }
}
