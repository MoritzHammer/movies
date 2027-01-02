//! „Nachtragen“: bekannte Filme und Serien zum Antippen oder Wischen, die meistbewerteten zuerst. Eingetragen wird wie überall
//! über `diary`. Nur mehrere Staffeln auf einmal und das „Nein“ beim Wischen gehen hier durch.

use std::collections::HashSet;

use axum::{
    extract::{Query, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};

use crate::{
    diary::{self, Viewing},
    discover::{mine, Entry, Row},
    titles,
    tmdb::{Bar, Kind},
    Movies,
};

/// Bekannt reicht, gut muss es nicht gewesen sein.
const KNOWN: Bar = Bar { rating: "0", votes: "500" };
/// So weit blättert hier niemand. Danach hilft die Suche.
const MAX_PAGE: u32 = 50;
const MAX_SEASONS: i64 = 100;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/catchup", get(list))
        .route("/catchup/not-seen", put(not_seen).delete(forget))
        .route("/catchup/seasons", post(seasons))
        .with_state(app)
}

#[derive(Deserialize)]
struct Page {
    kind: Kind,
    #[serde(default)]
    page: u32,
}

#[derive(Serialize)]
struct Card {
    #[serde(flatten)]
    row: Row,
    /// Beim Wischen schon mit „Nein“ beantwortet.
    not_seen: bool,
}

#[derive(Serialize)]
struct Known {
    entries: Vec<Card>,
    more: bool,
}

async fn list(State(app): State<Movies>, user: CurrentUser, Query(Page { kind, page }): Query<Page>) -> AppResult<Json<Known>> {
    let page = page.clamp(1, MAX_PAGE);
    let (found, pages) = app.tmdb.titles_on(kind, &[], false, &[], KNOWN, page).await?;
    let found: Vec<Entry> = found.into_iter().map(|(t, _)| Entry { kind, poster: t.poster, ..Entry::new(t.tmdb_id, t.title, t.year) }).collect();
    let no: HashSet<i64> = sqlx::query_scalar("SELECT tmdb_id FROM not_seen WHERE user_id = ? AND kind = ?").bind(user.id).bind(kind).fetch_all(&app.kit.db).await?.into_iter().collect();
    let entries = mine(&app, &user, &found).await?.into_iter().map(|row| Card { not_seen: no.contains(&row.tmdb_id), row }).collect();
    Ok(Json(Known { entries, more: page < pages.min(MAX_PAGE) }))
}

#[derive(Deserialize)]
struct Answer {
    kind: Kind,
    tmdb_id: i64,
    /// false nimmt die Antwort zurück.
    not_seen: bool,
}

async fn not_seen(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Answer>) -> AppResult<StatusCode> {
    let query = if input.not_seen { "INSERT OR IGNORE INTO not_seen (user_id, kind, tmdb_id) VALUES (?, ?, ?)" } else { "DELETE FROM not_seen WHERE user_id = ? AND kind = ? AND tmdb_id = ?" };
    sqlx::query(query).bind(user.id).bind(input.kind).bind(input.tmdb_id).execute(&app.kit.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct All {
    kind: Kind,
}

/// Zeigt alles mit „Nein“ noch einmal.
async fn forget(State(app): State<Movies>, user: CurrentUser, Query(All { kind }): Query<All>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM not_seen WHERE user_id = ? AND kind = ?").bind(user.id).bind(kind).execute(&app.kit.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Seasons {
    tmdb_id: i64,
    /// Die letzte gesehene Staffel.
    through: i64,
    #[serde(flatten)]
    viewing: Viewing,
}

/// „Bis Staffel 3“: je Staffel ein Eintrag, wie überall. Die Sterne gehören zur letzten.
async fn seasons(State(app): State<Movies>, user: CurrentUser, Json(mut input): Json<Seasons>) -> AppResult<(StatusCode, Json<serde_json::Value>)> {
    if !(1..=MAX_SEASONS).contains(&input.through) {
        return Err(AppError::bad("So viele Staffeln gibt es nicht."));
    }
    let when = input.viewing.check(&app.kit).await?;
    let title_id = titles::title_id(&app, &user, Kind::Serie, input.tmdb_id).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    let (mut ids, mut watchlist_id) = (vec![], None);
    for season in 1..=input.through {
        let mut viewing = input.viewing.clone();
        viewing.season = Some(season);
        viewing.rating = viewing.rating.filter(|_| season == input.through);
        let (id, off) = diary::enter(&mut tx, &user, title_id, &when, &viewing).await?;
        ids.push(id);
        watchlist_id = watchlist_id.or(off);
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "ids": ids, "watchlist_id": watchlist_id }))))
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::{app, app_with, UNREACHABLE};

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("nachtragen").await;
        let body = json!({ "kind": "film", "tmdb_id": 949, "watched_on": "2024", "rating": 9 });
        assert_eq!(call(&app, "alice", "POST", "/api/diary", Some(body)).await.0, 201);
        let heat = async |user: &str| -> Value {
            let (status, found) = call(&app, user, "GET", "/api/catchup?kind=film", None).await;
            assert_eq!(status, 200);
            found["entries"].as_array().unwrap().iter().find(|e| e["tmdb_id"] == 949).unwrap().clone()
        };
        assert_eq!((&heat("alice").await["seen"], &heat("alice").await["rating"]), (&json!(true), &json!(9)));
        assert_eq!((&heat("bob").await["seen"], &heat("bob").await["rating"]), (&json!(false), &Value::Null));
        let (_, shows) = call(&app, "bob", "GET", "/api/catchup?kind=serie&page=1", None).await;
        let show = json!({ "tmdb_id": 1396, "through": 3, "watched_on": "-2026", "rating": 8 });
        assert_eq!(call(&app, "alice", "POST", "/api/catchup/seasons", Some(show)).await.1["ids"].as_array().unwrap().len(), 3);
        let (_, list) = call(&app, "alice", "GET", "/api/diary", None).await;
        let found: Vec<_> = list.as_array().unwrap().iter().filter(|e| e["kind"] == "serie").map(|e| (e["season"].as_i64().unwrap(), e["watched_on"].as_str().unwrap(), e["rating"].as_i64())).collect();
        assert_eq!(found, [(3, "-2026", Some(8)), (2, "-2026", None), (1, "-2026", None)]);
        assert_eq!(call(&app, "bob", "GET", "/api/diary", None).await.1, json!([]));
        for through in [0, 101] {
            assert_eq!(call(&app, "alice", "POST", "/api/catchup/seasons", Some(json!({ "tmdb_id": 1396, "through": through, "watched_on": "" }))).await.0, 400);
        }

        // „Nein“ merkt sich jeder nur für sich, und nur der eigene Stand lässt sich vergessen.
        let no = |not_seen: bool| Some(json!({ "kind": "film", "tmdb_id": 949, "not_seen": not_seen }));
        for _ in 0..2 {
            assert_eq!(call(&app, "alice", "PUT", "/api/catchup/not-seen", no(true)).await.0, 204);
        }
        assert_eq!((&heat("alice").await["not_seen"], &heat("bob").await["not_seen"]), (&json!(true), &json!(false)));
        call(&app, "bob", "PUT", "/api/catchup/not-seen", no(false)).await;
        call(&app, "bob", "DELETE", "/api/catchup/not-seen?kind=film", None).await;
        call(&app, "alice", "DELETE", "/api/catchup/not-seen?kind=serie", None).await;
        assert_eq!(heat("alice").await["not_seen"], true);
        call(&app, "alice", "DELETE", "/api/catchup/not-seen?kind=film", None).await;
        assert_eq!(heat("alice").await["not_seen"], false);
        assert_eq!((&shows["entries"][0]["title"], &shows["entries"][0]["kind"], &shows["more"]), (&json!("Breaking Bad"), &json!("serie"), &json!(false)));
    }

    #[tokio::test]
    async fn ohne_tmdb_kommt_eine_klare_meldung() {
        let (_, app) = app_with("nachtragen-ausfall", UNREACHABLE.into()).await;
        assert_eq!(call(&app, "alice", "GET", "/api/catchup?kind=film", None).await.0, 502);
    }
}
