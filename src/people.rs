//! Besetzung und Regie: wer mitspielt, was ein Nutzer von jemandem gesehen hat und seine häufigsten Namen,
//! Genres und Länder. Die Angaben zu Personen gehören allen, was gesehen ist, nur dem Nutzer.

use std::collections::HashSet;

use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use bauhaus_kit::{AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};

use crate::{
    tmdb::{Kind, Person, Title},
    Movies,
};

/// So viele Namen je Liste in der Statistik.
const TOP: i64 = 10;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/people/{id}", get(show)).route("/people/{id}/films", get(unsaved)).route("/stats/top", get(top)).with_state(app)
}

/// Ersetzt die Personen eines Titels.
pub async fn save(tx: &mut Transaction<'static, Sqlite>, title_id: i64, people: &[Person]) -> AppResult<()> {
    sqlx::query("DELETE FROM title_people WHERE title_id = ?").bind(title_id).execute(&mut **tx).await?;
    let list = serde_json::to_string(people)?;
    sqlx::query(
        "INSERT INTO people (id, name, photo) SELECT value ->> 'id', value ->> 'name', value ->> 'photo' FROM json_each(?) WHERE true
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, photo = excluded.photo",
    )
    .bind(&list)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO title_people (title_id, person_id, role, position, character)
         SELECT ?, value ->> 'id', value ->> 'role', key, value ->> 'character' FROM json_each(?)",
    )
    .bind(title_id)
    .bind(&list)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn of_title(app: &Movies, kind: Kind, tmdb_id: i64) -> AppResult<Vec<Person>> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.name, p.photo, tp.role, tp.character FROM title_people tp JOIN people p ON p.id = tp.person_id JOIN titles t ON t.id = tp.title_id
         WHERE t.kind = ? AND t.tmdb_id = ? ORDER BY tp.position",
    )
    .bind(kind)
    .bind(tmdb_id)
    .fetch_all(&app.kit.db)
    .await?)
}

/// Ein eigener Titel mit dieser Person. Die Sterne sind die neuesten für den Film oder die ganze Serie.
#[derive(Serialize, sqlx::FromRow)]
struct Mine {
    kind: Kind,
    tmdb_id: i64,
    title: String,
    year: Option<i64>,
    poster: Option<String>,
    /// Sonst steht er nur auf der Watchlist.
    seen: bool,
    rating: Option<i64>,
    /// Rolle im Film. Leer bei Regie, oder wenn TMDB keine nennt.
    character: Option<String>,
}

#[derive(Serialize)]
struct Page {
    name: String,
    photo: Option<String>,
    titles: Vec<Mine>,
}

async fn show(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<Json<Page>> {
    let known: Option<(String, Option<String>)> = sqlx::query_as("SELECT name, photo FROM people WHERE id = ?").bind(id).fetch_optional(&app.kit.db).await?;
    // Von einem nur angesehenen Titel aus ist die Person hier noch unbekannt.
    let (name, photo) = match known {
        Some(known) => known,
        None => app.tmdb.person(id).await?,
    };
    let titles = sqlx::query_as(
        "SELECT t.kind, t.tmdb_id, t.title, t.year, COALESCE(c.path, t.poster) AS poster,
            EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL) AS seen,
            (SELECT v.rating FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL AND v.season IS NULL AND v.rating IS NOT NULL
                ORDER BY v.watched_on DESC, v.id DESC LIMIT 1) AS rating,
            (SELECT tp.character FROM title_people tp WHERE tp.title_id = t.id AND tp.person_id = ?2 AND tp.role = 'besetzung') AS character
         FROM titles t LEFT JOIN poster_choices c ON c.title_id = t.id AND c.user_id = ?1
         WHERE t.id IN (SELECT title_id FROM title_people WHERE person_id = ?2)
            AND (EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL)
                OR EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL))
         ORDER BY t.year DESC, t.title",
    )
    .bind(user.id)
    .bind(id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(Page { name, photo, titles }))
}

/// Filme dieser Person, die der Nutzer weder gesehen noch vorgemerkt noch unter den Lieblingen hat.
/// Eine eigene Abfrage, damit die Seite auch ohne TMDB aufgeht.
async fn unsaved(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<Json<Vec<Title>>> {
    let mut films = app.tmdb.films_of(id).await?;
    let saved: Vec<i64> = sqlx::query_scalar(
        "SELECT t.tmdb_id FROM titles t WHERE t.kind = 'film' AND (
            EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL)
            OR EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL)
            OR EXISTS (SELECT 1 FROM favorites f WHERE f.title_id = t.id AND f.user_id = ?1))",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let saved: HashSet<i64> = saved.into_iter().collect();
    films.retain(|film| !saved.contains(&film.tmdb_id));
    Ok(Json(films))
}

#[derive(Deserialize)]
struct Period {
    /// Leer heißt alles.
    #[serde(default)]
    jahr: String,
    #[serde(default)]
    art: String,
}

#[derive(Serialize, sqlx::FromRow)]
struct Often {
    id: i64,
    name: String,
    n: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct Count {
    name: String,
    n: i64,
}

#[derive(Serialize)]
struct Top {
    cast: Vec<Often>,
    directors: Vec<Often>,
    genres: Vec<Count>,
    /// Kürzel wie „DE“.
    countries: Vec<Count>,
    /// So viele gesehene Titel haben noch keine Angaben.
    missing: i64,
}

/// Gesehene Titel dieses Nutzers im Zeitraum, jeder einmal.
const SEEN: &str = "WITH seen AS (SELECT DISTINCT t.id, t.genres, t.countries, t.credits, t.owner_id FROM viewings v JOIN titles t ON t.id = v.title_id
    WHERE v.user_id = ?1 AND v.deleted_at IS NULL AND (?2 = '' OR substr(v.watched_on, 1, 4) = ?2) AND (?3 = '' OR t.kind = ?3))";

/// Jeder Titel zählt einmal, egal wie oft oder in wie vielen Staffeln gesehen. Personen erst ab zwei Titeln.
async fn top(State(app): State<Movies>, user: CurrentUser, Query(period): Query<Period>) -> AppResult<Json<Top>> {
    let db = &app.kit.db;
    let people = async |role: &str| -> AppResult<Vec<Often>> {
        let query = format!(
            "{SEEN} SELECT p.id, p.name, COUNT(*) AS n FROM seen JOIN title_people tp ON tp.title_id = seen.id AND tp.role = ?4 JOIN people p ON p.id = tp.person_id
             GROUP BY p.id HAVING n > 1 ORDER BY n DESC, SUM(tp.position), p.name LIMIT ?5"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(query)).bind(user.id).bind(&period.jahr).bind(&period.art).bind(role).bind(TOP).fetch_all(db).await?)
    };
    // Genres und Länder stehen als Liste mit Komma im Titel.
    let words = async |column: &str| -> AppResult<Vec<Count>> {
        let query = format!(
            "{SEEN} SELECT trim(w.value) AS name, COUNT(*) AS n FROM seen, json_each('[' || replace(json_quote(seen.{column}), ',', '\",\"') || ']') w
             WHERE seen.{column} IS NOT NULL GROUP BY 1 ORDER BY n DESC, name LIMIT ?4"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(query)).bind(user.id).bind(&period.jahr).bind(&period.art).bind(TOP).fetch_all(db).await?)
    };
    let missing = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("{SEEN} SELECT COUNT(*) FROM seen WHERE credits = 0 AND owner_id IS NULL")))
        .bind(user.id)
        .bind(&period.jahr)
        .bind(&period.art)
        .fetch_one(db)
        .await?;
    Ok(Json(Top { cast: people("besetzung").await?, directors: people("regie").await?, genres: words("genres").await?, countries: words("countries").await?, missing }))
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::{app, app_with, UNREACHABLE};

    async fn show(app: &Router, user: &str, path: &str) -> Value {
        let (status, found) = call(app, user, "GET", path, None).await;
        assert_eq!(status, 200, "{found}");
        found
    }

    async fn log(app: &Router, user: &str, kind: &str, id: i64, season: Option<i64>, day: &str) {
        let body = json!({ "kind": kind, "tmdb_id": id, "season": season, "watched_on": day, "rating": 9 });
        assert_eq!(call(app, user, "POST", "/api/diary", Some(body)).await.0, 201);
    }

    /// Pflichttest für jeden Bereich: Personen sind gemeinsam, das Gesehene nicht.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("personen-isolation").await;
        for (kind, id, season) in [("film", 949, None), ("film", 950, None), ("serie", 1396, Some(1)), ("serie", 1396, Some(2))] {
            log(&app, "alice", kind, id, season, "2026-01-02").await;
        }
        let page = show(&app, "alice", "/api/people/1158").await;
        assert_eq!((&page["name"], &page["photo"], page["titles"].as_array().unwrap().len()), (&json!("Al Pacino"), &json!("/pacino.jpg"), 2));
        assert_eq!(page["titles"][1]["character"], "Vincent Hanna");
        assert_eq!((&page["titles"][1]["seen"], &page["titles"][1]["rating"]), (&json!(true), &json!(9)));
        let top = show(&app, "alice", "/api/stats/top").await;
        assert_eq!((&top["cast"], &top["directors"], &top["missing"]), (&json!([{ "id": 1158, "name": "Al Pacino", "n": 2 }, { "id": 380, "name": "Robert De Niro", "n": 2 }]), &json!([{ "id": 638, "name": "Michael Mann", "n": 2 }]), &json!(0)));
        assert_eq!(top["genres"], json!([{ "name": "Drama", "n": 2 }, { "name": "Krimi", "n": 2 }]));
        assert_eq!(top["countries"], json!([{ "name": "US", "n": 2 }, { "name": "DE", "n": 1 }]));
        assert_eq!(show(&app, "alice", "/api/stats/top?art=serie").await["genres"][0]["n"], 1);
        assert_eq!(show(&app, "alice", "/api/stats/top?jahr=2020").await, json!({ "cast": [], "directors": [], "genres": [], "countries": [], "missing": 0 }));

        assert_eq!(show(&app, "bob", "/api/people/1158").await["titles"], json!([]));
        assert_eq!(show(&app, "bob", "/api/stats/top").await["cast"], json!([]));
        call(&app, "bob", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 949 }))).await;
        let titles = show(&app, "bob", "/api/people/1158").await["titles"].clone();
        assert_eq!((titles.as_array().unwrap().len(), &titles[0]["seen"], &titles[0]["rating"]), (1, &json!(false), &Value::Null));
    }

    #[tokio::test]
    async fn nicht_gespeicherte_filme_je_nutzer() {
        let (_, app) = app("personen-ungespeichert").await;
        let ids = async |user: &str| show(&app, user, "/api/people/1158/films").await.as_array().unwrap().iter().map(|f| f["tmdb_id"].as_i64().unwrap()).collect::<Vec<_>>();
        // Meiste Stimmen zuerst, jeder einmal, ohne Produktion, Erotik und Unbrauchbares.
        assert_eq!(ids("alice").await, [949, 950, 12]);
        log(&app, "alice", "film", 949, None, "2026-01-02").await;
        let (_, entry) = call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 950 }))).await;
        assert_eq!(ids("alice").await, [12]);
        assert_eq!(ids("bob").await, [949, 950, 12]);
        // Von der Watchlist entfernt heißt wieder nicht gespeichert. Ein Liebling zählt als gespeichert.
        assert_eq!(call(&app, "alice", "DELETE", &format!("/api/watchlist/{}", entry["id"]), None).await.0, 204);
        assert_eq!(ids("alice").await, [950, 12]);
        assert_eq!(call(&app, "bob", "PUT", "/api/favorites/film", Some(json!({ "tmdb_ids": [950] }))).await.0, 204);
        assert_eq!(ids("bob").await, [949, 12]);

        let (_, off) = app_with("personen-ungespeichert-ausfall", UNREACHABLE.into()).await;
        assert_eq!(call(&off, "alice", "GET", "/api/people/1158/films", None).await.0, 502);
    }

    #[tokio::test]
    async fn titelseite_nennt_personen_auch_ohne_eintrag() {
        let (_, app) = app("personen-titel").await;
        let people = |details: Value| details["people"].as_array().unwrap().iter().map(|p| format!("{} {}", p["role"].as_str().unwrap(), p["name"].as_str().unwrap())).collect::<Vec<_>>();
        let expected = ["regie Michael Mann", "besetzung Al Pacino", "besetzung Robert De Niro"];
        assert_eq!(people(show(&app, "alice", "/api/titles/film/949").await), expected);
        // Noch nicht gespeichert: Den Namen kennt dann nur TMDB.
        assert_eq!(show(&app, "alice", "/api/people/1158").await, json!({ "name": "Al Pacino", "photo": "/pacino.jpg", "titles": [] }));
        assert_eq!(call(&app, "alice", "GET", "/api/people/5", None).await.0, 404);
        log(&app, "alice", "film", 949, None, "2026-01-02").await;
        assert_eq!(people(show(&app, "alice", "/api/titles/film/949").await), expected);
    }

    #[tokio::test]
    async fn alte_titel_ohne_angaben_zaehlen_als_fehlend_und_kommen_nach() {
        let (movies, app) = app("personen-nachholen").await;
        log(&app, "alice", "film", 949, None, "2026-01-02").await;
        sqlx::raw_sql("DELETE FROM title_people; UPDATE titles SET credits = 0, countries = NULL").execute(&movies.kit.db).await.unwrap();
        assert_eq!(show(&app, "alice", "/api/stats/top").await["missing"], 1);
        assert_eq!(crate::titles::refresh_old(&movies).await.unwrap(), 1);
        assert_eq!(show(&app, "alice", "/api/stats/top").await["missing"], 0);
        assert_eq!(show(&app, "alice", "/api/people/638").await["titles"][0]["title"], "Heat");

        let (_, off) = app_with("personen-ausfall", UNREACHABLE.into()).await;
        assert_eq!(show(&off, "alice", "/api/stats/top").await["cast"], json!([]));
    }
}
