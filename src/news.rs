//! „Neu für dich“: Anfragen von Freunden, zusammen Geschautes, Einladungen in Gruppen, neue Staffeln gesehener Serien, neue Teile gesehener Filmreihen
//! und in Jellyfin fertig Geschautes. „Entdecken“ zeigt davon die Staffeln und Filme.
//! Alles wird bei jedem Aufruf berechnet. Gespeichert ist nur, was jemand ausgeblendet hat.

use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::{
    friends, groups, jellyfin, rounds, sagas, titles,
    tmdb::{Kind, Title},
    together, Movies,
};

/// So viele Vorschläge auf einmal. Sind sie erledigt, rücken die nächsten nach.
const MAX_SEEN: usize = 30;
const PARALLEL: usize = 8;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/news", get(show))
        .route("/discover/new", get(fresh))
        .route("/news/dismiss", post(dismiss))
        .route("/news/dismiss-seen", post(dismiss_seen))
        .route("/news/restore", post(restore))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct NewSeason {
    #[serde(flatten)]
    #[sqlx(flatten)]
    title: Title,
    first_season: i64,
    last_season: i64,
    air_date: String,
}

/// In Jellyfin gesehen, hier noch nicht eingetragen.
#[derive(Debug, Clone, sqlx::FromRow)]
struct Open {
    kind: Kind,
    tmdb_id: i64,
    season: Option<i64>,
    episodes: i64,
    day: String,
}

#[derive(Serialize)]
struct Seen {
    #[serde(flatten)]
    title: Title,
    season: Option<i64>,
    watched_on: String,
}

#[derive(Serialize)]
struct News {
    /// Einladungen in Gruppen, auf die der Nutzer noch nicht geantwortet hat.
    invitations: Vec<groups::Group>,
    /// Wer mit dem Nutzer teilen möchte, was er gesehen hat, und auf seine Zusage wartet.
    friends: Vec<friends::Person>,
    /// Gruppen, die gerade einen Film suchen und auf den Nutzer warten.
    rounds: Vec<rounds::Waiting>,
    /// Was andere mit dem Nutzer geschaut haben und ihm anbieten.
    together: Vec<together::Offer>,
    seasons: Vec<NewSeason>,
    films: Vec<sagas::NewFilm>,
    seen: Vec<Seen>,
    /// Es gibt mehr Vorschläge als gezeigt.
    more: bool,
    /// Ist der Nutzer mit Jellyfin verbunden, und wenn es klemmt, warum.
    jellyfin: bool,
    problem: Option<String>,
}

async fn show(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<News>> {
    let seasons = new_seasons(&app, &user).await?;
    let (open, problem) = match open(&app, &user).await? {
        Ok(open) => (open, None),
        Err(problem) => (vec![], Some(problem)),
    };
    let (seen, more) = finished(&app, &user, open).await?;
    Ok(Json(News { invitations: groups::invitations(&app, &user).await?, friends: friends::requests(&app, &user).await?, rounds: rounds::waiting(&app, &user).await?, together: together::offers(&app, &user, None).await?, seasons, films: sagas::new_films(&app, &user).await?, seen, more, jellyfin: jellyfin::connected(&app, &user).await?, problem }))
}

/// Die Kachel bei „Entdecken“: nur, was es Neues zu schauen gibt, ohne Jellyfin zu fragen.
#[derive(Serialize)]
struct Fresh {
    seasons: Vec<NewSeason>,
    films: Vec<sagas::NewFilm>,
}

async fn fresh(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Fresh>> {
    sagas::fetch_missing(&app, &user).await?;
    Ok(Json(Fresh { seasons: new_seasons(&app, &user).await?, films: sagas::new_films(&app, &user).await? }))
}

/// Erschienen, nachdem der Nutzer mit der Serie angefangen hat, und noch nicht gesehen. Ältere Staffeln
/// sind keine Neuigkeit. Je Serie eine Zeile, auch wenn mehrere Staffeln dazugekommen sind.
async fn new_seasons(app: &Movies, user: &CurrentUser) -> AppResult<Vec<NewSeason>> {
    let rows = sqlx::query_as(
        "SELECT t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime,
            MIN(s.season) AS first_season, MAX(s.season) AS last_season, MAX(s.air_date) AS air_date
         FROM title_seasons s JOIN titles t ON t.id = s.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = ?1
         WHERE s.air_date <= date('now', 'localtime')
            AND s.air_date > (SELECT MIN(v.seen_by) FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL
                AND (v.season >= s.season OR (v.season IS NULL AND v.seen_by >= s.air_date)))
            AND NOT EXISTS (SELECT 1 FROM dismissals d WHERE d.user_id = ?1 AND d.source = 'staffel' AND d.kind = t.kind
                AND d.tmdb_id = t.tmdb_id AND d.season >= s.season)
            AND NOT EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL AND w.state = 'abgebrochen')
         GROUP BY t.id ORDER BY MAX(s.air_date) DESC, t.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(rows)
}

/// Neueste zuerst. Eingetragen heißt: eine Sichtung am selben Tag oder später. Ein Tag Spielraum, weil
/// ein Abend über Mitternacht geht. Ein Eintrag für die ganze Serie gilt für alle Staffeln.
async fn open(app: &Movies, user: &CurrentUser) -> AppResult<Result<Vec<Open>, String>> {
    let plays = match jellyfin::plays(app, user).await? {
        Some(Ok(plays)) => plays,
        Some(Err(problem)) => return Ok(Err(problem)),
        None => return Ok(Ok(vec![])),
    };
    let rows = sqlx::query_as(
        "WITH plays AS (
            SELECT value ->> 'kind' AS kind, value ->> 'tmdb_id' AS tmdb_id, value ->> 'season' AS season, value ->> 'episodes' AS episodes,
                date(MAX(value ->> 'at'), 'localtime') AS day
            FROM json_each(?2) GROUP BY 1, 2, 3)
         SELECT * FROM plays p WHERE p.day IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM viewings v JOIN titles t ON t.id = v.title_id
                WHERE v.user_id = ?1 AND v.deleted_at IS NULL AND t.kind = p.kind AND t.tmdb_id = p.tmdb_id
                    AND (v.season IS NULL OR v.season = p.season) AND v.seen_by >= date(p.day, '-1 day'))
            AND NOT EXISTS (SELECT 1 FROM dismissals d WHERE d.user_id = ?1 AND d.source = 'jellyfin' AND d.kind = p.kind
                AND d.tmdb_id = p.tmdb_id AND d.season = COALESCE(p.season, 0) AND d.day >= p.day)
            AND NOT EXISTS (SELECT 1 FROM corrections c JOIN titles t ON t.id = c.title_id WHERE c.user_id = ?1 AND t.kind = p.kind AND t.tmdb_id = p.tmdb_id AND c.day >= p.day)
         ORDER BY p.day DESC, p.kind, p.tmdb_id, p.season DESC",
    )
    .bind(user.id)
    .bind(serde_json::to_string(&*plays)?)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Ok(rows))
}

/// Ergänzt die Filmdaten und lässt Staffeln weg, die noch laufen oder nicht zu Ende gesehen sind.
async fn finished(app: &Movies, user: &CurrentUser, open: Vec<Open>) -> AppResult<(Vec<Seen>, bool)> {
    let mut seen = vec![];
    for batch in open.chunks(PARALLEL) {
        let mut tasks = JoinSet::new();
        for (i, item) in batch.iter().cloned().enumerate() {
            let (app, user) = (app.clone(), user.clone());
            tasks.spawn(async move { (i, one(&app, &user, item).await) });
        }
        let mut found = vec![];
        while let Some(done) = tasks.join_next().await {
            let (i, result) = done?;
            match result {
                Ok(Some(item)) => found.push((i, item)),
                // Ohne TMDB fehlen nur die Vorschläge, deren Angaben noch nie geholt wurden.
                Ok(None) | Err(AppError::NotFound | AppError::Upstream(_)) => {}
                Err(err) => return Err(err),
            }
        }
        found.sort_by_key(|(i, _)| *i);
        seen.extend(found.into_iter().map(|(_, item)| item));
        if seen.len() > MAX_SEEN {
            break;
        }
    }
    let more = seen.len() > MAX_SEEN;
    seen.truncate(MAX_SEEN);
    Ok((seen, more))
}

async fn one(app: &Movies, user: &CurrentUser, item: Open) -> AppResult<Option<Seen>> {
    let title_id = titles::title_id(app, user, item.kind, item.tmdb_id).await?;
    let mut title = titles::current(app, user, item.kind, item.tmdb_id).await?;
    if let Some(season) = item.season {
        let done: Option<bool> = sqlx::query_scalar("SELECT complete AND episodes > 0 AND episodes <= ? FROM title_seasons WHERE title_id = ? AND season = ?")
            .bind(item.episodes)
            .bind(title_id)
            .bind(season)
            .fetch_optional(&app.kit.db)
            .await?;
        if done != Some(true) {
            return Ok(None);
        }
    }
    title.poster = crate::posters::chosen(app, user, item.kind, item.tmdb_id).await?.or(title.poster);
    Ok(Some(Seen { title, season: item.season, watched_on: item.day }))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    Jellyfin,
    Staffel,
    Teil,
}

#[derive(Deserialize)]
struct Dismissal {
    source: Source,
    kind: Kind,
    tmdb_id: i64,
    season: Option<i64>,
    /// Nur bei Jellyfin: der Tag aus dem Vorschlag.
    watched_on: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Ids {
    ids: Vec<i64>,
}

const DISMISS: &str = "INSERT INTO dismissals (user_id, source, kind, tmdb_id, season, day) VALUES (?, ?, ?, ?, COALESCE(?, 0), ?)
    ON CONFLICT DO UPDATE SET day = excluded.day RETURNING id";

async fn dismiss(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Dismissal>) -> AppResult<(StatusCode, Json<Ids>)> {
    let (source, day) = match (input.source, input.watched_on, input.season) {
        (Source::Jellyfin, Some(day), _) => {
            let valid: bool = sqlx::query_scalar("SELECT date(?1) IS ?1").bind(&day).fetch_one(&app.kit.db).await?;
            if !valid {
                return Err(AppError::bad("Das Datum ist ungültig."));
            }
            ("jellyfin", day)
        }
        (Source::Staffel, _, Some(_)) => ("staffel", String::new()),
        // Ein neuer Teil einer Filmreihe steht in derselben Spalte, mit Art „film“ und ohne Staffel.
        (Source::Teil, _, None) if input.kind == Kind::Film => ("staffel", String::new()),
        _ => return Err(AppError::bad("Dieser Hinweis ist unvollständig.")),
    };
    let id = sqlx::query_scalar(DISMISS)
        .bind(user.id)
        .bind(source)
        .bind(input.kind)
        .bind(input.tmdb_id)
        .bind(input.season)
        .bind(day)
        .fetch_one(&app.kit.db)
        .await?;
    Ok((StatusCode::CREATED, Json(Ids { ids: vec![id] })))
}

/// Blendet alles aus Jellyfin aus, auch was noch nachrücken würde. Künftig Gesehenes erscheint wieder.
async fn dismiss_seen(State(app): State<Movies>, user: CurrentUser) -> AppResult<(StatusCode, Json<Ids>)> {
    let open = open(&app, &user).await?.map_err(AppError::Upstream)?;
    let mut tx = begin_write(&app.kit.db).await?;
    let mut ids = vec![];
    for item in open {
        let id = sqlx::query_scalar(DISMISS)
            .bind(user.id)
            .bind("jellyfin")
            .bind(item.kind)
            .bind(item.tmdb_id)
            .bind(item.season)
            .bind(item.day)
            .fetch_one(&mut *tx)
            .await?;
        ids.push(id);
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Ids { ids })))
}

async fn restore(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Ids>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM dismissals WHERE user_id = ? AND id IN (SELECT value FROM json_each(?))")
        .bind(user.id)
        .bind(serde_json::to_string(&input.ids)?)
        .execute(&app.kit.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::{app, app_with, jellyfin_login, UNREACHABLE};

    async fn news(app: &Router, user: &str) -> Value {
        let (status, news) = call(app, user, "GET", "/api/news", None).await;
        assert_eq!(status, 200);
        news
    }

    fn short(news: &Value) -> Vec<(String, Option<i64>, String)> {
        let text = |v: &Value| v.as_str().unwrap().to_string();
        news["seen"].as_array().unwrap().iter().map(|s| (text(&s["title"]), s["season"].as_i64(), text(&s["watched_on"]))).collect()
    }

    async fn log(app: &Router, user: &str, body: Value) {
        assert_eq!(call(app, user, "POST", "/api/diary", Some(body)).await.0, 201);
    }

    fn show(season: Option<i64>, day: &str) -> Value {
        json!({ "kind": "serie", "tmdb_id": 1396, "season": season, "watched_on": day })
    }

    /// Alice hat in Jellyfin Heat, Staffel 1 ganz und Staffel 2 halb gesehen. Staffel 5 läuft noch.
    #[tokio::test]
    async fn fertig_geschautes_wird_vorgeschlagen_bis_es_eingetragen_ist() {
        let (_, app) = app("news-jellyfin").await;
        assert!(short(&news(&app, "alice").await).is_empty());
        jellyfin_login(&app, "alice", "Alice").await;
        let heat = ("Heat".to_string(), None, "2026-03-07".to_string());
        let first = ("Breaking Bad".to_string(), Some(1), "2026-02-10".to_string());
        assert_eq!(short(&news(&app, "alice").await), [heat.clone(), first.clone()]);

        // Früher schon gesehen: Das hier war ein weiteres Mal. Am Vortag eingetragen: derselbe Abend.
        log(&app, "alice", json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2020-01-01" })).await;
        assert_eq!(short(&news(&app, "alice").await).len(), 2);
        log(&app, "alice", json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2026-03-06" })).await;
        assert_eq!(short(&news(&app, "alice").await), [first]);
        log(&app, "alice", show(None, "2026-02-10")).await;
        assert!(short(&news(&app, "alice").await).is_empty());
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("news-isolation").await;
        jellyfin_login(&app, "alice", "Alice").await;
        jellyfin_login(&app, "bob", "Bob").await;
        log(&app, "alice", show(Some(1), "2020-01-01")).await;
        let own = news(&app, "alice").await;
        assert_eq!((own["seasons"].as_array().unwrap().len(), own["seen"].as_array().unwrap().len()), (1, 2));
        assert_eq!(news(&app, "bob").await, json!({ "invitations": [], "friends": [], "rounds": [], "together": [], "seasons": [], "films": [], "seen": [], "more": false, "jellyfin": true, "problem": null }));

        let (status, gone) = call(&app, "alice", "POST", "/api/news/dismiss-seen", None).await;
        assert_eq!(status, 201);
        assert!(short(&news(&app, "alice").await).is_empty());
        assert_eq!(call(&app, "bob", "POST", "/api/news/restore", Some(gone.clone())).await.0, 204);
        assert!(short(&news(&app, "alice").await).is_empty());
        assert_eq!(call(&app, "alice", "POST", "/api/news/restore", Some(gone)).await.0, 204);
        assert_eq!(short(&news(&app, "alice").await).len(), 2);

        let one = json!({ "source": "jellyfin", "kind": "film", "tmdb_id": 949, "watched_on": "2026-03-07" });
        assert_eq!(call(&app, "bob", "POST", "/api/news/dismiss", Some(one.clone())).await.0, 201);
        assert_eq!(short(&news(&app, "alice").await).len(), 2);
        for _ in 0..2 {
            assert_eq!(call(&app, "alice", "POST", "/api/news/dismiss", Some(one.clone())).await.0, 201);
        }
        assert_eq!(short(&news(&app, "alice").await).len(), 1);
    }

    /// Breaking Bad im Test: Staffel 1 bis 3 von 2008 bis 2010, 4 von 2021, 5 von 2022, 6 erst 2999.
    #[tokio::test]
    async fn neue_staffeln_nur_wenn_sie_wirklich_neu_sind() {
        let (_, app) = app("news-staffeln").await;
        let range = async |user: &str| {
            let news = news(&app, user).await;
            news["seasons"].as_array().unwrap().first().map(|s| (s["first_season"].as_i64().unwrap(), s["last_season"].as_i64().unwrap()))
        };
        // Nur vorgemerkt ist nicht gesehen.
        call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await;
        assert_eq!(range("alice").await, None);
        log(&app, "alice", show(Some(1), "2020-01-01")).await;
        assert_eq!(range("alice").await, Some((4, 5)));
        // Noch einmal von vorn ändert nichts, Staffel 4 schon.
        log(&app, "alice", show(Some(1), "2025-01-01")).await;
        assert_eq!(range("alice").await, Some((4, 5)));
        log(&app, "alice", show(Some(4), "2025-01-01")).await;
        assert_eq!(range("alice").await, Some((5, 5)));

        let (_, gone) = call(&app, "alice", "POST", "/api/news/dismiss", Some(json!({ "source": "staffel", "kind": "serie", "tmdb_id": 1396, "season": 5 }))).await;
        assert_eq!(range("alice").await, None);
        call(&app, "alice", "POST", "/api/news/restore", Some(gone)).await;
        assert_eq!(range("alice").await, Some((5, 5)));

        // Von Abgebrochenem kommt nichts mehr, von Pausiertem schon.
        for (state, expected) in [("abgebrochen", None), ("pausiert", Some((5, 5)))] {
            call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396, "state": state }))).await;
            assert_eq!(range("alice").await, expected);
        }

        log(&app, "bob", show(None, "2021-12-31")).await;
        assert_eq!(range("bob").await, Some((5, 5)));
        log(&app, "bob", show(None, "2023-01-01")).await;
        assert_eq!(range("bob").await, None);
    }

    #[tokio::test]
    async fn unvollstaendiges_und_ausfaelle_werden_gemeldet() {
        let (_, app) = app("news-fehler").await;
        for body in [
            json!({ "source": "jellyfin", "kind": "film", "tmdb_id": 949 }),
            json!({ "source": "jellyfin", "kind": "film", "tmdb_id": 949, "watched_on": "gestern" }),
            json!({ "source": "staffel", "kind": "serie", "tmdb_id": 1396 }),
        ] {
            assert_eq!(call(&app, "alice", "POST", "/api/news/dismiss", Some(body)).await.0, 400);
        }
        // Anmeldung dort abgelaufen: Der Rest geht trotzdem.
        jellyfin_login(&app, "carla", "Abgelaufen").await;
        assert!(news(&app, "carla").await["problem"].as_str().unwrap().contains("gilt nicht mehr"));
        let (_, app) = app_with("news-ausfall", UNREACHABLE.into()).await;
        jellyfin_login(&app, "alice", "Alice").await;
        assert!(short(&news(&app, "alice").await).is_empty());
    }

    /// Eine ganze Serie ohne Tag nachgetragen: Alle erschienenen Staffeln gelten als gesehen.
    #[tokio::test]
    async fn nachgetragene_serie_meldet_keine_alten_staffeln() {
        let (_, app) = app("news-nachgetragen").await;
        log(&app, "alice", show(None, "")).await;
        assert_eq!(news(&app, "alice").await["seasons"], json!([]));
        let (_, diary) = call(&app, "alice", "GET", "/api/diary", None).await;
        assert!(diary[0]["episodes"].as_i64().unwrap() > 0);
    }
}
