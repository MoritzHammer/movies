//! „Meine Streamingdienste“: welche Dienste ein Nutzer hat und was von seiner Watchlist dort läuft.
//! Die Angebote stammen von JustWatch über TMDB und werden höchstens einmal am Tag je Titel geholt.

use std::time::Duration;

use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::{
    iptv::{self, Wanted},
    tmdb::{plain_name, Kind, Provider},
    Movies,
};

const PARALLEL: usize = 8;
/// Etwas kürzer als ein Tag, damit der tägliche Lauf immer vor dem Nutzer dran ist.
const MAX_AGE: &str = "-20 hours";
const MAX_SERVICES: usize = 100;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/streaming", get(show)).route("/streaming/services", get(services).put(choose)).with_state(app)
}

/// Ein Dienst zur Auswahl. Mit und ohne Werbung ist er derselbe, deshalb mehrere Nummern.
#[derive(Serialize)]
struct Service {
    name: String,
    logo: Option<String>,
    ids: Vec<i64>,
    chosen: bool,
}

#[derive(Deserialize)]
struct Choice {
    ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Offer {
    name: String,
    logo: Option<String>,
}

#[derive(Serialize)]
struct Available {
    kind: Kind,
    tmdb_id: i64,
    services: Vec<Offer>,
}

#[derive(Serialize)]
struct Overview {
    /// Hat der Nutzer überhaupt Dienste gewählt?
    chosen: bool,
    titles: Vec<Available>,
    /// Einige Angaben fehlen oder sind älter, weil TMDB nicht antwortet.
    problem: Option<String>,
}

pub async fn chosen(app: &Movies, user: &CurrentUser) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar("SELECT provider_id FROM services WHERE user_id = ?").bind(user.id).fetch_all(&app.kit.db).await?)
}

async fn services(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Service>>> {
    let mine = chosen(&app, &user).await?;
    let mut out: Vec<Service> = vec![];
    if app.iptv.is_some() {
        out.push(Service { name: iptv::NAME.into(), logo: None, ids: vec![iptv::SERVICE], chosen: mine.contains(&iptv::SERVICE) });
    }
    for Provider { id, name, logo } in app.tmdb.services().await? {
        let plain = plain_name(&name);
        let known = out.iter_mut().find(|s| s.name == plain);
        match known {
            Some(service) => {
                if !service.ids.contains(&id) {
                    service.ids.push(id);
                }
                service.chosen |= mine.contains(&id);
            }
            None => out.push(Service { name: plain.into(), logo, ids: vec![id], chosen: mine.contains(&id) }),
        }
    }
    Ok(Json(out))
}

/// Ersetzt die ganze Auswahl.
async fn choose(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Choice>) -> AppResult<StatusCode> {
    if input.ids.len() > MAX_SERVICES || input.ids.iter().any(|id| *id < 0) {
        return Err(AppError::bad("Diese Auswahl geht nicht."));
    }
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM services WHERE user_id = ?").bind(user.id).execute(&mut *tx).await?;
    sqlx::query("INSERT OR IGNORE INTO services (user_id, provider_id) SELECT ?, value FROM json_each(?)")
        .bind(user.id)
        .bind(serde_json::to_string(&input.ids)?)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Was von der eigenen Watchlist bei den eigenen Diensten läuft. Neu Vorgemerktes wird dabei gleich nachgesehen.
async fn show(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Overview>> {
    if chosen(&app, &user).await?.is_empty() {
        return Ok(Json(Overview { chosen: false, titles: vec![], problem: None }));
    }
    let problem = refresh(&app, Some(user.id)).await?;
    let rows: Vec<(Kind, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT t.kind, t.tmdb_id, o.name, o.logo FROM watchlist w JOIN titles t ON t.id = w.title_id
         JOIN title_offers o ON o.title_id = t.id JOIN services s ON s.provider_id = o.provider_id AND s.user_id = w.user_id
         WHERE w.user_id = ? AND w.deleted_at IS NULL ORDER BY t.id, length(o.name), o.name",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let mut titles: Vec<Available> = vec![];
    for (kind, tmdb_id, name, logo) in rows {
        if titles.last().is_none_or(|t| (t.kind, t.tmdb_id) != (kind, tmdb_id)) {
            titles.push(Available { kind, tmdb_id, services: vec![] });
        }
        let services = &mut titles.last_mut().expect("eben angelegt").services;
        let name = plain_name(&name).to_string();
        if services.iter().all(|s| s.name != name) {
            services.push(Offer { name, logo });
        }
    }
    let listed: Vec<Wanted> = sqlx::query_as("SELECT t.kind, t.tmdb_id, t.title, t.original_title, t.year FROM watchlist w JOIN titles t ON t.id = w.title_id WHERE w.user_id = ? AND w.deleted_at IS NULL")
        .bind(user.id)
        .fetch_all(&app.kit.db)
        .await?;
    for (kind, tmdb_id) in iptv::available(&app, &user, &listed).await? {
        let offer = Offer { name: iptv::NAME.into(), logo: None };
        match titles.iter_mut().find(|t| (t.kind, t.tmdb_id) == (kind, tmdb_id)) {
            Some(title) => title.services.push(offer),
            None => titles.push(Available { kind, tmdb_id, services: vec![offer] }),
        }
    }
    Ok(Json(Overview { chosen: true, titles, problem }))
}

pub async fn refresh_daily(app: Movies) {
    let mut day = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
    loop {
        day.tick().await;
        if let Err(err) = refresh(&app, None).await {
            tracing::warn!(error = ?err, "refreshing offers failed");
        }
    }
}

/// Sieht für vorgemerkte Titel nach, bei denen es zu lange her ist: für einen Nutzer oder für alle, die Dienste gewählt haben.
/// Fällt TMDB aus, bleiben die alten Angaben stehen, und die Meldung sagt warum.
async fn refresh(app: &Movies, only: Option<i64>) -> AppResult<Option<String>> {
    let old: Vec<(i64, Kind, i64)> = sqlx::query_as(
        "SELECT DISTINCT t.id, t.kind, t.tmdb_id FROM watchlist w JOIN titles t ON t.id = w.title_id
         WHERE w.deleted_at IS NULL AND t.owner_id IS NULL AND (?1 IS NULL OR w.user_id = ?1) AND EXISTS (SELECT 1 FROM services s WHERE s.user_id = w.user_id)
            AND (t.offers_at IS NULL OR t.offers_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?2))",
    )
    .bind(only)
    .bind(MAX_AGE)
    .fetch_all(&app.kit.db)
    .await?;
    for batch in old.chunks(PARALLEL) {
        let mut tasks = JoinSet::new();
        for &(title_id, kind, tmdb_id) in batch {
            let app = app.clone();
            tasks.spawn(async move { (title_id, app.tmdb.providers(kind, tmdb_id).await) });
        }
        let mut problem = None;
        while let Some(done) = tasks.join_next().await {
            let (title_id, found) = done?;
            match found {
                Ok(found) => store(app, title_id, found.subscription.into_iter().chain(found.free).map(|o| o.provider).collect()).await?,
                Err(AppError::NotFound) => store(app, title_id, vec![]).await?,
                Err(AppError::Upstream(text)) => problem = Some(text),
                Err(err) => return Err(err),
            }
        }
        if problem.is_some() {
            return Ok(problem);
        }
    }
    Ok(None)
}

async fn store(app: &Movies, title_id: i64, offers: Vec<Provider>) -> AppResult<()> {
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM title_offers WHERE title_id = ?").bind(title_id).execute(&mut *tx).await?;
    for offer in offers {
        sqlx::query("INSERT OR IGNORE INTO title_offers (title_id, provider_id, name, logo) VALUES (?, ?, ?, ?)")
            .bind(title_id)
            .bind(offer.id)
            .bind(offer.name)
            .bind(offer.logo)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE titles SET offers_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?").bind(title_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::{app, app_with, UNREACHABLE};

    async fn choose(app: &Router, user: &str, ids: &[i64]) {
        assert_eq!(call(app, user, "PUT", "/api/streaming/services", Some(json!({ "ids": ids }))).await.0, 204);
    }

    async fn show(app: &Router, user: &str) -> Value {
        let (status, found) = call(app, user, "GET", "/api/streaming", None).await;
        assert_eq!(status, 200);
        found
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("streaming").await;
        for (kind, id) in [("film", 949), ("serie", 1396)] {
            call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": kind, "tmdb_id": id }))).await;
        }
        assert_eq!(show(&app, "alice").await, json!({ "chosen": false, "titles": [], "problem": null }));
        choose(&app, "alice", &[8]).await;
        let heat = json!([{ "kind": "film", "tmdb_id": 949, "services": [{ "name": "Netflix", "logo": "/n.jpg" }] }]);
        assert_eq!(show(&app, "alice").await["titles"], heat);

        // Bob hat denselben Dienst, aber nichts vorgemerkt.
        assert_eq!(show(&app, "bob").await["chosen"], false);
        choose(&app, "bob", &[8]).await;
        assert_eq!(show(&app, "bob").await["titles"], json!([]));
        choose(&app, "bob", &[]).await;
        assert_eq!(show(&app, "alice").await["titles"], heat);
        assert_eq!(call(&app, "bob", "GET", "/api/streaming/services", None).await.1[0]["chosen"], false);

        // Leihen und Kaufen zählt nicht.
        choose(&app, "alice", &[2]).await;
        assert_eq!(show(&app, "alice").await["titles"], json!([]));
    }

    #[tokio::test]
    async fn dienste_ohne_laeden_und_mit_werbung_zusammengefasst() {
        let (_, app) = app("streaming-dienste").await;
        choose(&app, "alice", &[1796]).await;
        let (status, list) = call(&app, "alice", "GET", "/api/streaming/services", None).await;
        assert_eq!(status, 200);
        assert_eq!(list, json!([
            { "name": "Netflix", "logo": "/l.jpg", "ids": [8, 1796], "chosen": true },
            { "name": "WOW", "logo": "/l.jpg", "ids": [30], "chosen": false },
        ]));
        assert_eq!(call(&app, "alice", "PUT", "/api/streaming/services", Some(json!({ "ids": [-1] }))).await.0, 400);
    }

    #[tokio::test]
    async fn ohne_tmdb_gelten_die_alten_angaben() {
        let (movies, app) = app_with("streaming-ausfall", UNREACHABLE.into()).await;
        sqlx::query("INSERT INTO titles (id, kind, tmdb_id, title, original_title, offers_at) VALUES (1, 'film', 949, 'Heat', 'Heat', '2020-01-01T00:00:00Z')").execute(&movies.kit.db).await.unwrap();
        sqlx::query("INSERT INTO title_offers (title_id, provider_id, name) VALUES (1, 8, 'Netflix')").execute(&movies.kit.db).await.unwrap();
        call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 949 }))).await;
        choose(&app, "alice", &[8]).await;
        let found = show(&app, "alice").await;
        assert_eq!(found["titles"][0]["services"][0]["name"], "Netflix");
        assert!(found["problem"].as_str().unwrap().contains("nicht erreichbar"));
    }
}
