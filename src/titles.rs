//! Filmdaten von TMDB in der eigenen Datenbank, damit das Tagebuch auch ohne TMDB lesbar bleibt.

use std::time::Duration;

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::Serialize;

use crate::{
    diary::{self, Entry},
    tmdb::{Kind, Person, Providers, Title},
    iptv::{self, Wanted},
    jellyfin,
    own, people, posters, sagas, streaming, together, watchlist, year_list, Movies,
};

/// TMDB erlaubt höchstens 6 Monate. Monatlich, damit auch die Bewertungen von TMDB frisch bleiben.
const MAX_AGE: &str = "-1 month";
/// Serien, die jemand schaut oder vorgemerkt hat, und neue Filme der Watchlist öfter: Staffeln und Termine sollen bald auffallen.
const MAX_AGE_NEWS: &str = "-7 days";
/// Pause zwischen zwei Titeln beim Auffrischen.
const BREATH: Duration = Duration::from_millis(100);
/// So viele Fehler hintereinander heißen: TMDB ist weg, morgen weiter.
const GIVE_UP_AFTER: u32 = 5;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/titles/{kind}/{tmdb_id}", get(show)).route("/titles/{kind}/{tmdb_id}/providers", get(providers)).with_state(app)
}

/// Alles für die Seite eines Titels: Angaben, Watchlist und der eigene Verlauf.
#[derive(Serialize)]
struct Details {
    #[serde(flatten)]
    title: Title,
    watchlist_id: Option<i64>,
    /// „Schaue ich gerade“
    started: bool,
    /// Pausiert oder abgebrochen.
    state: Option<watchlist::State>,
    /// Stand bei Angefangenem, siehe `position`.
    at_season: Option<i64>,
    at_episode: Option<i64>,
    at_minute: Option<i64>,
    /// Bei Vorgemerktem, was als Nächstes dran ist, bei Gesehenem, was man bald wieder sehen will.
    priority: Option<i64>,
    /// Jahre, für die der Titel vorgemerkt ist, siehe `year_list`.
    list_years: Vec<i64>,
    /// Seite des Titels bei Jellyseerr, wenn es eingerichtet ist.
    jellyseerr: Option<String>,
    /// Der Nutzer hat IPTV gewählt, und der Anbieter führt den Titel.
    iptv: bool,
    /// Im Jellyfin des Nutzers.
    jellyfin: bool,
    /// Regie, dann Besetzung.
    people: Vec<Person>,
    viewings: Vec<Entry>,
    /// Was andere dem Nutzer zu diesem Titel anbieten.
    together: Vec<together::Offer>,
}

async fn show(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<Json<Details>> {
    let mut title = current(&app, &user, kind, tmdb_id).await?;
    title.poster = posters::chosen(&app, &user, kind, tmdb_id).await?.or(title.poster);
    // Nur Angesehenes bringt sie frisch von TMDB mit, alles andere steht in der Datenbank.
    let people = if title.people.is_empty() { people::of_title(&app, kind, tmdb_id).await? } else { std::mem::take(&mut title.people) };
    let wanted = Wanted { kind, tmdb_id, title: title.title.clone(), original_title: title.original_title.clone(), year: title.year };
    let iptv = !iptv::available(&app, &user, &[wanted]).await?.is_empty();
    let listed = watchlist::active(&app, &user, kind, tmdb_id).await?;
    let viewings = diary::entries(&app, &user, Some((kind, tmdb_id))).await?;
    Ok(Json(Details {
        title,
        watchlist_id: listed.map(|l| l.id),
        started: listed.is_some_and(|l| l.started),
        state: listed.and_then(|l| l.state),
        at_season: listed.and_then(|l| l.at_season),
        at_episode: listed.and_then(|l| l.at_episode),
        at_minute: listed.and_then(|l| l.at_minute),
        priority: listed.and_then(|l| l.priority).or_else(|| viewings.first()?.priority),
        list_years: year_list::years_of(&app, &user, kind, tmdb_id).await?,
        jellyseerr: app.jellyseerr.as_ref().filter(|_| !own::is_own(tmdb_id)).map(|j| j.link(kind, tmdb_id)),
        iptv,
        jellyfin: jellyfin::has(&app, &user, kind, tmdb_id).await?,
        people,
        viewings,
        together: together::offers(&app, &user, Some((kind, tmdb_id))).await?,
    }))
}

/// Immer frisch und nicht gespeichert, denn das Angebot wechselt oft.
/// Wo ein Titel läuft und was es dort kostet, die Dienste des Nutzers zuerst.
async fn providers(State(app): State<Movies>, user: CurrentUser, Path((kind, tmdb_id)): Path<(Kind, i64)>) -> AppResult<Json<Providers>> {
    let mine = streaming::chosen(&app, &user).await?;
    let mut found = app.tmdb.providers(kind, tmdb_id).await?;
    for offer in &mut found.subscription {
        offer.mine = mine.contains(&offer.provider.id);
    }
    found.subscription.sort_by_key(|o| !o.mine);
    Ok(Json(found))
}

/// Angaben zum Titel. Gespeicherte, die älter als ein Tag sind, werden erneuert, etwa für neue Staffeln.
/// Ist TMDB weg, gelten die gespeicherten. Nur Angesehenes wird nicht gespeichert.
pub async fn current(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<Title> {
    if own::is_own(tmdb_id) {
        return own::title(app, user, kind, tmdb_id).await;
    }
    let known: Option<(bool,)> = sqlx::query_as("SELECT tmdb_votes IS NOT NULL AND credits = 1 AND fetched_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day') FROM titles WHERE kind = ? AND tmdb_id = ?")
        .bind(kind)
        .bind(tmdb_id)
        .fetch_optional(&app.kit.db)
        .await?;
    match known {
        None => return app.tmdb.title(kind, tmdb_id).await,
        Some((true,)) => {}
        Some((false,)) => {
            if let Ok(title) = app.tmdb.title(kind, tmdb_id).await {
                save(app, title).await?;
            }
        }
    }
    let title = sqlx::query_as("SELECT * FROM titles WHERE kind = ? AND tmdb_id = ?").bind(kind).bind(tmdb_id).fetch_one(&app.kit.db).await?;
    Ok(title)
}

/// Nummer des Titels in der eigenen Datenbank. Unbekannte werden bei TMDB geholt.
pub async fn title_id(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<i64> {
    if own::is_own(tmdb_id) { own::title_id(app, user, kind, tmdb_id).await } else { from_tmdb(app, kind, tmdb_id).await }
}

/// Dasselbe ohne Nutzer, nur für Titel von TMDB.
pub async fn from_tmdb(app: &Movies, kind: Kind, tmdb_id: i64) -> AppResult<i64> {
    let known = sqlx::query_scalar("SELECT id FROM titles WHERE kind = ? AND tmdb_id = ?")
        .bind(kind)
        .bind(tmdb_id)
        .fetch_optional(&app.kit.db)
        .await?;
    match known {
        Some(id) => Ok(id),
        None => save(app, app.tmdb.title(kind, tmdb_id).await?).await,
    }
}

async fn save(app: &Movies, title: Title) -> AppResult<i64> {
    let mut tx = begin_write(&app.kit.db).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO titles (kind, tmdb_id, imdb_id, title, original_title, year, poster, tmdb_rating, tmdb_votes, seasons, runtime,
            backdrop, overview, genres, trailer, countries, saga_id, credits)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1)
         ON CONFLICT (kind, tmdb_id) DO UPDATE SET imdb_id = excluded.imdb_id, title = excluded.title,
            original_title = excluded.original_title, year = excluded.year, poster = excluded.poster, tmdb_rating = excluded.tmdb_rating,
            tmdb_votes = excluded.tmdb_votes, seasons = excluded.seasons, runtime = excluded.runtime,
            backdrop = excluded.backdrop, overview = excluded.overview, genres = excluded.genres, trailer = excluded.trailer,
            countries = excluded.countries, saga_id = excluded.saga_id, credits = 1,
            fetched_at = excluded.fetched_at
         RETURNING id",
    )
    .bind(title.kind)
    .bind(title.tmdb_id)
    .bind(title.imdb_id)
    .bind(title.title)
    .bind(title.original_title)
    .bind(title.year)
    .bind(title.poster)
    .bind(title.tmdb_rating)
    .bind(title.tmdb_votes)
    .bind(title.seasons)
    .bind(title.runtime)
    .bind(title.about.backdrop)
    .bind(title.about.overview)
    .bind(title.about.genres)
    .bind(title.about.trailer)
    .bind(title.countries)
    .bind(title.saga.unwrap_or(0))
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM title_seasons WHERE title_id = ?").bind(id).execute(&mut *tx).await?;
    for season in title.season_list {
        // date() macht aus einem unlesbaren Datum ein leeres. Eine doppelte Staffel zählt einmal.
        sqlx::query("INSERT OR REPLACE INTO title_seasons (title_id, season, air_date, episodes, complete) VALUES (?, ?, date(?), ?, ?)")
            .bind(id)
            .bind(season.number)
            .bind(season.air_date)
            .bind(season.episodes)
            .bind(season.complete)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("DELETE FROM title_dates WHERE title_id = ?").bind(id).execute(&mut *tx).await?;
    for (what, day) in title.dates {
        sqlx::query("INSERT INTO title_dates (title_id, what, day) SELECT ?1, ?2, date(?3) WHERE date(?3) IS NOT NULL").bind(id).bind(what).bind(day).execute(&mut *tx).await?;
    }
    people::save(&mut tx, id, &title.people).await?;
    tx.commit().await?;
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
        if let Err(err) = sagas::refresh(&app).await {
            tracing::warn!(error = ?err, "refreshing sagas failed");
        }
    }
}

/// Titel, die ein Import geholt und dann niemand übernommen hat.
async fn forget_unused(app: &Movies) -> AppResult<()> {
    sqlx::query(
        "DELETE FROM titles WHERE fetched_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1)
            AND NOT EXISTS (SELECT 1 FROM viewings WHERE title_id = titles.id)
            AND NOT EXISTS (SELECT 1 FROM watchlist WHERE title_id = titles.id)
            AND NOT EXISTS (SELECT 1 FROM year_list WHERE title_id = titles.id)
            AND NOT EXISTS (SELECT 1 FROM poster_choices WHERE title_id = titles.id)
            AND NOT EXISTS (SELECT 1 FROM favorites WHERE title_id = titles.id)
            AND NOT EXISTS (SELECT 1 FROM corrections WHERE title_id = titles.id OR to_title_id = titles.id)
            AND NOT EXISTS (SELECT 1 FROM import_matches WHERE title_id = titles.id)",
    )
    .bind(MAX_AGE)
    .execute(&app.kit.db)
    .await?;
    // Angaben zu Bestenlisten werden beim Ansehen erneuert. Sieht die lange niemand an, müssen sie weg.
    sqlx::query("DELETE FROM list_titles WHERE fetched_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-5 months')").execute(&app.kit.db).await?;
    sqlx::query("DELETE FROM rounds WHERE created_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-30 days')").execute(&app.kit.db).await?;
    sqlx::query("UPDATE decisions SET genres = NULL WHERE genres IS NOT NULL AND decided_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-5 months')").execute(&app.kit.db).await?;
    sqlx::query("DELETE FROM people WHERE NOT EXISTS (SELECT 1 FROM title_people WHERE person_id = people.id)").execute(&app.kit.db).await?;
    sqlx::query("DELETE FROM outside_ratings WHERE fetched_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1) AND NOT EXISTS (SELECT 1 FROM titles t WHERE t.imdb_id = outside_ratings.imdb_id)")
        .bind(MAX_AGE)
        .execute(&app.kit.db)
        .await?;
    Ok(())
}

/// Holt alte Filmdaten neu. Was sich nicht holen lässt, bleibt stehen und ist morgen wieder dran.
pub async fn refresh_old(app: &Movies) -> AppResult<u32> {
    forget_unused(app).await?;
    let old: Vec<(Kind, i64)> = sqlx::query_as(
        "SELECT kind, tmdb_id FROM titles t WHERE owner_id IS NULL AND (tmdb_votes IS NULL OR credits = 0 OR (kind = 'film' AND saga_id IS NULL) OR fetched_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1)
            OR (kind = 'serie' AND fetched_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?2)
                AND (EXISTS (SELECT 1 FROM viewings WHERE title_id = t.id) OR EXISTS (SELECT 1 FROM watchlist WHERE title_id = t.id)))
            OR (kind = 'film' AND fetched_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?2) AND COALESCE(year, 9999) >= strftime('%Y', 'now') - 1
                AND EXISTS (SELECT 1 FROM watchlist WHERE title_id = t.id AND deleted_at IS NULL)))
         ORDER BY fetched_at",
    )
    .bind(MAX_AGE)
    .bind(MAX_AGE_NEWS)
    .fetch_all(&app.kit.db)
    .await?;
    let (mut done, mut failed) = (0, 0);
    for (kind, tmdb_id) in old {
        // Nach einem Update können es viele sein, TMDB soll davon wenig merken.
        tokio::time::sleep(BREATH).await;
        match app.tmdb.title(kind, tmdb_id).await {
            Ok(title) => {
                save(app, title).await?;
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
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    async fn add_old(app: &Movies, tmdb_id: i64) {
        sqlx::query(
            "INSERT INTO titles (kind, tmdb_id, title, original_title, fetched_at)
             VALUES ('film', ?, 'Alter Name', 'Alt', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-6 months'))",
        )
        .bind(tmdb_id)
        .execute(&app.kit.db)
        .await
        .unwrap();
        sqlx::query("INSERT OR IGNORE INTO users (id, username) VALUES (1, 'alice')").execute(&app.kit.db).await.unwrap();
        sqlx::query("INSERT INTO watchlist (user_id, title_id) SELECT 1, id FROM titles WHERE tmdb_id = ?").bind(tmdb_id).execute(&app.kit.db).await.unwrap();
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

        // Ein Liebling bleibt, auch wenn er sonst nirgends steht.
        sqlx::query("INSERT INTO favorites (user_id, title_id, position) SELECT 1, id, 1 FROM titles WHERE tmdb_id = 999999").execute(&app.kit.db).await.unwrap();
        sqlx::query("DELETE FROM watchlist").execute(&app.kit.db).await.unwrap();
        refresh_old(&app).await.unwrap();
        assert_eq!(names(&app).await, ["Heat", "Alter Name"]);

        // Auch der falsche Titel bleibt, solange die Korrektur gilt.
        sqlx::query("DELETE FROM favorites").execute(&app.kit.db).await.unwrap();
        sqlx::query("INSERT INTO corrections (user_id, title_id, to_title_id, day, before) SELECT 1, id, (SELECT id FROM titles WHERE tmdb_id = 949), '2026-01-01', '{}' FROM titles WHERE tmdb_id = 999999")
            .execute(&app.kit.db)
            .await
            .unwrap();
        refresh_old(&app).await.unwrap();
        assert_eq!(names(&app).await, ["Heat", "Alter Name"]);

        // Was niemand braucht, verschwindet nach einem Monat.
        sqlx::query("DELETE FROM corrections").execute(&app.kit.db).await.unwrap();
        refresh_old(&app).await.unwrap();
        assert_eq!(names(&app).await, ["Heat"]);
    }

    #[tokio::test]
    async fn ausfall_von_tmdb_laesst_filmdaten_stehen() {
        let (app, _) = app_with("auffrischen-ausfall", UNREACHABLE.into()).await;
        add_old(&app, 949).await;
        assert_eq!(refresh_old(&app).await.unwrap(), 0);
        assert_eq!(names(&app).await, ["Alter Name"]);
    }

    #[tokio::test]
    async fn seite_zeigt_nur_den_eigenen_verlauf() {
        let (_, app) = app("verlauf").await;
        for (user, season, note) in [("alice", json!(2), json!("mit Bob")), ("alice", Value::Null, Value::Null), ("bob", json!(1), Value::Null)] {
            let body = json!({ "kind": "serie", "tmdb_id": 1396, "season": season, "watched_on": "2026-01-02", "rating": 9, "note": note });
            assert_eq!(call(&app, user, "POST", "/api/diary", Some(body)).await.0, 201);
        }
        call(&app, "bob", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await;
        let (status, page) = call(&app, "alice", "GET", "/api/titles/serie/1396", None).await;
        assert_eq!(status, 200);
        assert_eq!((&page["title"], &page["seasons"], &page["tmdb_rating"], &page["tmdb_votes"]), (&json!("Breaking Bad"), &json!(5), &json!(8.9), &json!(15000)));
        assert_eq!(page["runtime"], 47);
        assert_eq!((&page["backdrop"], &page["genres"], &page["trailer"]), (&json!("/bb-szene.jpg"), &json!("Drama, Krimi"), &json!("abc-DE_1")));
        assert_eq!(page["overview"], "Ein Lehrer wird kriminell.");
        assert_eq!(page["jellyseerr"], "https://anfragen.example/tv/1396");
        assert_eq!(page["watchlist_id"], Value::Null);
        assert_eq!(page["viewings"].as_array().unwrap().len(), 2);
        assert_eq!((&page["viewings"][1]["season"], &page["viewings"][1]["note"]), (&json!(2), &json!("mit Bob")));
    }

    #[tokio::test]
    async fn anbieter_nur_aus_deutschland_und_ohne_doppelte() {
        let (_, app) = app("anbieter").await;
        let (status, found) = call(&app, "alice", "GET", "/api/titles/film/949/providers", None).await;
        assert_eq!(status, 200);
        let abo = |name: &str, logo: Option<&str>, mine: bool| json!({ "name": name, "logo": logo, "cost": "subscription", "mine": mine });
        assert_eq!(found["subscription"], json!([abo("Netflix", Some("/n.jpg"), false), abo("WOW with Ads", None, false)]));
        let costs = |list: &Value| list.as_array().unwrap().iter().map(|o| format!("{} {}", o["name"].as_str().unwrap(), o["cost"].as_str().unwrap())).collect::<Vec<_>>();
        assert_eq!(costs(&found["free"]), ["ARD Mediathek free", "Joyn ads"]);
        assert_eq!(costs(&found["buy"]), ["Apple TV rent_or_buy", "MagentaTV rent", "Sky Store buy"]);

        // Die eigenen Dienste stehen vorn, bei anderen ändert das nichts.
        assert_eq!(call(&app, "alice", "PUT", "/api/streaming/services", Some(json!({ "ids": [30] }))).await.0, 204);
        let (_, hers) = call(&app, "alice", "GET", "/api/titles/film/949/providers", None).await;
        assert_eq!(hers["subscription"], json!([abo("WOW with Ads", None, true), abo("Netflix", Some("/n.jpg"), false)]));
        let (_, his) = call(&app, "bob", "GET", "/api/titles/film/949/providers", None).await;
        assert_eq!(his, found);
        let (_, none) = call(&app, "alice", "GET", "/api/titles/serie/1396/providers", None).await;
        assert_eq!(none, json!({ "link": null, "subscription": [], "free": [], "buy": [] }));
    }

    #[tokio::test]
    async fn seite_geht_ohne_speichern_und_ohne_tmdb() {
        let (movies, app) = app("nur-ansehen").await;
        assert_eq!(call(&app, "alice", "GET", "/api/titles/film/949", None).await.0, 200);
        assert_eq!(call(&app, "alice", "GET", "/api/titles/film/5", None).await.0, 404);
        assert_eq!(names(&movies).await.len(), 0);

        let (movies, app) = app_with("seite-ausfall", UNREACHABLE.into()).await;
        add_old(&movies, 949).await;
        let (status, page) = call(&app, "alice", "GET", "/api/titles/film/949", None).await;
        assert_eq!((status, &page["title"]), (200, &json!("Alter Name")));
    }
}
