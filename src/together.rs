//! „Zusammen geschaut“: Wer einen Stand oder eine Sichtung einträgt, bietet sie Freunden und Mitgliedern seiner Gruppen an.
//! Beim anderen ändert sich erst etwas, wenn er es selbst übernimmt. Er sieht nur, was ihm angeboten wurde, nie Sterne oder Notiz.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, Transaction};

use crate::{
    diary::found,
    tmdb::{Kind, Title},
    Movies,
};

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/together/people", get(people))
        .route("/together/{id}/dismiss", post(dismiss))
        .route("/together/{id}/restore", post(restore))
        .with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Companion {
    id: i64,
    name: String,
    /// War beim letzten Eintrag zu diesem Titel dabei.
    usual: bool,
}

/// Was jemand dem Nutzer anbietet, und wo der Nutzer selbst gerade ist.
#[derive(Serialize, sqlx::FromRow)]
pub struct Offer {
    id: i64,
    #[serde(flatten)]
    #[sqlx(flatten)]
    title: Title,
    friend: String,
    /// Nur bei einer Sichtung. Ohne Tag ist es ein Stand.
    watched_on: Option<String>,
    season: Option<i64>,
    episode: Option<i64>,
    minute: Option<i64>,
    my_season: Option<i64>,
    my_episode: Option<i64>,
    my_minute: Option<i64>,
    /// Für „Rückgängig“: wie der Titel vorher auf der Watchlist stand.
    my_watchlist_id: Option<i64>,
    my_started: bool,
}

#[derive(Clone, Copy)]
pub struct Position {
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub minute: Option<i64>,
}

#[derive(Deserialize)]
struct TitleKey {
    kind: Kind,
    tmdb_id: i64,
}

async fn people(State(app): State<Movies>, user: CurrentUser, Query(title): Query<TitleKey>) -> AppResult<Json<Vec<Companion>>> {
    let rows = sqlx::query_as(
        "SELECT u.id, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS name,
            EXISTS (SELECT 1 FROM watched_with w JOIN titles t ON t.id = w.title_id WHERE w.user_id = ?1 AND w.friend_id = u.id AND t.kind = ?2 AND t.tmdb_id = ?3) AS usual
         FROM companions c JOIN users u ON u.id = c.friend_id WHERE c.user_id = ?1 ORDER BY name COLLATE NOCASE, u.id",
    )
    .bind(user.id)
    .bind(title.kind)
    .bind(title.tmdb_id)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(Json(rows))
}

/// Prüft, wem der Nutzer etwas anbieten darf, und merkt sich die Auswahl für das nächste Mal.
async fn choose(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64, with: &[i64]) -> AppResult<()> {
    sqlx::query("DELETE FROM watched_with WHERE user_id = ? AND title_id = ?").bind(user.id).bind(title_id).execute(&mut **tx).await?;
    if with.is_empty() {
        return Ok(());
    }
    let own: bool = sqlx::query_scalar("SELECT owner_id IS NOT NULL FROM titles WHERE id = ?").bind(title_id).fetch_one(&mut **tx).await?;
    if own {
        return Err(AppError::bad("Selbst eingetragene Titel siehst nur du."));
    }
    for friend in with {
        let allowed: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM companions WHERE user_id = ? AND friend_id = ?)").bind(user.id).bind(friend).fetch_one(&mut **tx).await?;
        if !allowed {
            return Err(AppError::NotFound);
        }
        sqlx::query("INSERT INTO watched_with (user_id, title_id, friend_id) VALUES (?, ?, ?) ON CONFLICT DO NOTHING").bind(user.id).bind(title_id).bind(friend).execute(&mut **tx).await?;
    }
    Ok(())
}

/// Bietet einen Stand an. Ein älterer desselben Titels ist damit überholt.
pub async fn offer_position(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64, with: &[i64], at: Position) -> AppResult<()> {
    choose(tx, user, title_id, with).await?;
    for friend in with {
        sqlx::query(
            "INSERT INTO together (from_id, to_id, title_id, season, episode, minute, at_viewing) VALUES (?, ?, ?, ?, ?, ?, (SELECT COALESCE(MAX(id), 0) FROM viewings))
             ON CONFLICT (from_id, to_id, title_id) WHERE viewing_id IS NULL DO UPDATE SET season = excluded.season, episode = excluded.episode, minute = excluded.minute,
                at_viewing = excluded.at_viewing, created_at = excluded.created_at, answered_at = NULL",
        )
        .bind(user.id)
        .bind(friend)
        .bind(title_id)
        .bind(at.season)
        .bind(at.episode)
        .bind(at.minute)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Bietet eine Sichtung an. Löscht der Nutzer sie wieder, ist auch das Angebot weg.
pub async fn offer_viewing(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64, with: &[i64], viewing_id: i64) -> AppResult<()> {
    choose(tx, user, title_id, with).await?;
    for friend in with {
        sqlx::query("INSERT INTO together (from_id, to_id, title_id, viewing_id) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING")
            .bind(user.id)
            .bind(friend)
            .bind(title_id)
            .bind(viewing_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Wer selbst einen Stand merkt, hat damit auf jeden angebotenen geantwortet.
pub async fn answer_positions(tx: &mut Transaction<'static, Sqlite>, user: &CurrentUser, title_id: i64) -> AppResult<()> {
    sqlx::query("UPDATE together SET answered_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE to_id = ? AND title_id = ? AND viewing_id IS NULL AND answered_at IS NULL")
        .bind(user.id)
        .bind(title_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Offene Angebote an den Nutzer, neueste zuerst, auf Wunsch nur zu einem Titel. Was er schon selbst so eingetragen hat,
/// fehlt: denselben Stand, eine Sichtung nach dem Angebot oder eine vom selben Abend. Ein Tag Spielraum wie bei Jellyfin.
/// Wer nicht mehr befreundet oder in derselben Gruppe ist, dessen Angebote verschwinden.
pub async fn offers(app: &Movies, user: &CurrentUser, only: Option<(Kind, i64)>) -> AppResult<Vec<Offer>> {
    let rows = sqlx::query_as(
        "SELECT o.id, t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS friend,
            v.watched AS watched_on, CASE WHEN o.viewing_id IS NULL THEN o.season ELSE v.season END AS season, o.episode, o.minute,
            at.at_season AS my_season, at.at_episode AS my_episode, at.at_minute AS my_minute,
            w.id AS my_watchlist_id, w.started_at IS NOT NULL AS my_started
         FROM together o JOIN companions c ON c.user_id = o.to_id AND c.friend_id = o.from_id
         JOIN users u ON u.id = o.from_id JOIN titles t ON t.id = o.title_id AND t.owner_id IS NULL
         LEFT JOIN viewings v ON v.id = o.viewing_id AND v.deleted_at IS NULL AND v.title_id = o.title_id
         LEFT JOIN watchlist w ON w.user_id = o.to_id AND w.title_id = o.title_id AND w.deleted_at IS NULL
         LEFT JOIN positions at ON at.watchlist_id = w.id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = o.to_id
         WHERE o.to_id = ?1 AND o.answered_at IS NULL AND (?2 IS NULL OR (t.kind = ?2 AND t.tmdb_id = ?3))
            AND CASE WHEN o.viewing_id IS NULL THEN
                NOT (at.watchlist_id IS NOT NULL AND at.at_season IS o.season AND at.at_episode IS o.episode AND (o.minute IS NULL OR at.at_minute IS o.minute))
                AND NOT EXISTS (SELECT 1 FROM viewings m WHERE m.user_id = o.to_id AND m.title_id = o.title_id AND m.deleted_at IS NULL
                    AND m.id > o.at_viewing AND (o.season IS NULL OR m.season IS NULL OR m.season >= o.season))
            ELSE v.id IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM viewings m WHERE m.user_id = o.to_id AND m.title_id = o.title_id AND m.deleted_at IS NULL
                    AND (m.season IS NULL OR m.season IS v.season) AND (m.id > v.id OR m.seen_by >= date(v.watched_on, '-1 day')))
            END
         ORDER BY o.created_at DESC, o.id DESC",
    )
    .bind(user.id)
    .bind(only.map(|o| o.0))
    .bind(only.map(|o| o.1))
    .fetch_all(&app.kit.db)
    .await?;
    Ok(rows)
}

async fn dismiss(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    answer(&app, &user, id, true).await
}

async fn restore(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    answer(&app, &user, id, false).await
}

/// Nur wem etwas angeboten wurde, kann darauf antworten.
async fn answer(app: &Movies, user: &CurrentUser, id: i64, done: bool) -> AppResult<StatusCode> {
    let rows = sqlx::query("UPDATE together SET answered_at = CASE WHEN ?1 THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END WHERE id = ?2 AND to_id = ?3")
        .bind(done)
        .bind(id)
        .bind(user.id)
        .execute(&app.kit.db)
        .await?;
    found(rows.rows_affected())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    const PATH: &str = "/api/watchlist/position";
    const PEOPLE: &str = "/api/together/people?kind=serie&tmdb_id=1396";

    /// Alice ist mit Bob befreundet und mit Carl in einer Gruppe. Dave kennt niemanden. Gibt die Nummern zurück.
    async fn circle(app: &Router) -> [i64; 4] {
        let names = ["alice", "bob", "carl", "dave"];
        for name in names {
            call(app, name, "GET", "/api/friends", None).await;
        }
        let mut ids = [0; 4];
        for (id, name) in ids.iter_mut().zip(names) {
            let (_, all) = call(app, if name == "alice" { "bob" } else { "alice" }, "GET", "/api/friends", None).await;
            *id = all["people"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["id"].as_i64().unwrap();
        }
        call(app, "alice", "POST", "/api/friends", Some(json!({ "user_id": ids[1] }))).await;
        call(app, "bob", "POST", "/api/friends", Some(json!({ "user_id": ids[0] }))).await;
        let (_, group) = call(app, "alice", "POST", "/api/groups", Some(json!({ "name": "Kino", "invite": [ids[2]] }))).await;
        call(app, "carl", "POST", &format!("/api/groups/{}/join", group["id"]), None).await;
        ids
    }

    async fn at(app: &Router, user: &str, season: i64, episode: i64, with: Value) -> u16 {
        let body = json!({ "kind": "serie", "tmdb_id": 1396, "season": season, "episode": episode, "with": with });
        call(app, user, "PUT", PATH, Some(body)).await.0.into()
    }

    async fn log(app: &Router, user: &str, season: Value, day: &str, with: Value) -> (u16, Value) {
        let body = json!({ "kind": "serie", "tmdb_id": 1396, "season": season, "watched_on": day, "rating": 7, "note": "geheim", "with": with });
        let (status, made) = call(app, user, "POST", "/api/diary", Some(body)).await;
        (status.into(), made["id"].clone())
    }

    /// Offene Angebote als [Staffel, Folge, Tag]. Die Seite des Titels muss dasselbe sagen wie „Neu für dich“.
    async fn open(app: &Router, user: &str) -> Value {
        let news = call(app, user, "GET", "/api/news", None).await.1["together"].clone();
        assert_eq!(call(app, user, "GET", "/api/titles/serie/1396", None).await.1["together"], news);
        assert!(!news.to_string().contains("geheim") && !news.to_string().contains("rating\":7"));
        news.as_array().unwrap().iter().map(|o| json!([o["season"], o["episode"], o["watched_on"]])).collect()
    }

    async fn first(app: &Router, user: &str) -> Value {
        call(app, user, "GET", "/api/news", None).await.1["together"][0].clone()
    }

    async fn stand(app: &Router, user: &str) -> Value {
        let (_, page) = call(app, user, "GET", "/api/titles/serie/1396", None).await;
        json!([page["at_season"], page["at_episode"]])
    }

    /// Pflichttest: Nur Freunde und Gruppenmitglieder, nur der Gefragte sieht es und antwortet, und von allein ändert sich nichts.
    #[tokio::test]
    async fn nur_wer_dabei_war_sieht_das_angebot() {
        let (_, app) = app("zusammen").await;
        let [alice, bob, carl, dave] = circle(&app).await;
        let person = |id: i64, name: &str| json!({ "id": id, "name": name, "usual": false });
        assert_eq!(call(&app, "alice", "GET", PEOPLE, None).await.1, json!([person(bob, "bob"), person(carl, "carl")]));
        assert_eq!(call(&app, "dave", "GET", PEOPLE, None).await.1, json!([]));
        // Ein Fremder in der Auswahl lässt alles, wie es war.
        for with in [json!([dave]), json!([bob, dave]), json!([alice]), json!([999])] {
            assert_eq!(at(&app, "alice", 5, 14, with.clone()).await, 404, "{with}");
            assert_eq!(log(&app, "alice", json!(1), "2026-01-02", with).await.0, 404);
        }
        assert_eq!(stand(&app, "alice").await, json!([null, null]));
        assert_eq!(call(&app, "alice", "GET", "/api/diary", None).await.1, json!([]));

        assert_eq!(at(&app, "alice", 5, 14, json!([bob])).await, 204);
        assert_eq!(open(&app, "bob").await, json!([[5, 14, null]]));
        assert_eq!(stand(&app, "bob").await, json!([null, null]));
        for other in ["alice", "carl", "dave"] {
            assert_eq!(open(&app, other).await, json!([]), "{other}");
        }
        let id = first(&app, "bob").await["id"].clone();
        for (other, what) in [("alice", "dismiss"), ("carl", "dismiss"), ("carl", "restore")] {
            assert_eq!(call(&app, other, "POST", &format!("/api/together/{id}/{what}"), None).await.0, 404);
        }

        // Ablehnen und zurückholen. Die Auswahl bleibt fürs nächste Mal, aber nur bei Alice.
        assert_eq!(call(&app, "bob", "POST", &format!("/api/together/{id}/dismiss"), None).await.0, 204);
        assert_eq!(open(&app, "bob").await, json!([]));
        call(&app, "bob", "POST", &format!("/api/together/{id}/restore"), None).await;
        assert_eq!(open(&app, "bob").await, json!([[5, 14, null]]));
        assert_eq!(call(&app, "alice", "GET", PEOPLE, None).await.1[0]["usual"], true);
        assert_eq!(call(&app, "bob", "GET", PEOPLE, None).await.1[0]["usual"], false);

        // Wer nicht mehr befreundet ist, sieht auch das Angebot nicht mehr.
        call(&app, "bob", "DELETE", &format!("/api/friends/{alice}"), None).await;
        assert_eq!(open(&app, "bob").await, json!([]));
        assert_eq!(at(&app, "alice", 5, 15, json!([bob])).await, 404);
    }

    #[tokio::test]
    async fn vom_stand_gilt_der_neueste_bis_zum_eigenen() {
        let (_, app) = app("zusammen-stand").await;
        let [_, bob, carl, _] = circle(&app).await;
        at(&app, "bob", 5, 10, Value::Null).await;
        at(&app, "alice", 5, 13, json!([bob, carl])).await;
        at(&app, "alice", 5, 14, json!([bob])).await;
        assert_eq!(open(&app, "bob").await, json!([[5, 14, null]]));
        assert_eq!(open(&app, "carl").await, json!([[5, 13, null]]));
        let offer = first(&app, "bob").await;
        assert_eq!((&offer["friend"], &offer["my_season"], &offer["my_episode"], &offer["my_started"]), (&json!("alice"), &json!(5), &json!(10), &json!(true)));

        // Übernehmen heißt denselben Stand merken. Ohne Auswahl bleibt, wer zuletzt dabei war.
        at(&app, "bob", 5, 14, Value::Null).await;
        assert_eq!(open(&app, "bob").await, json!([]));
        at(&app, "alice", 5, 14, Value::Null).await;
        assert_eq!(call(&app, "alice", "GET", PEOPLE, None).await.1[0]["usual"], true);
        // Denselben Stand noch einmal anzubieten, fragt Bob nicht noch einmal. Der nächste schon.
        at(&app, "alice", 5, 14, json!([bob])).await;
        assert_eq!(open(&app, "bob").await, json!([]));
        at(&app, "alice", 5, 15, json!([bob])).await;
        assert_eq!(open(&app, "bob").await, json!([[5, 15, null]]));

        // Löscht Alice ihren Stand, ist das Angebot weg. Hat Carl die Staffel danach gesehen, auch.
        call(&app, "alice", "DELETE", PATH, Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await;
        assert_eq!(open(&app, "bob").await, json!([]));
        at(&app, "alice", 5, 13, json!([carl])).await;
        log(&app, "carl", json!(4), "2026-01-02", Value::Null).await;
        assert_eq!(open(&app, "carl").await, json!([[5, 13, null]]));
        log(&app, "carl", json!(5), "2026-01-02", Value::Null).await;
        assert_eq!(open(&app, "carl").await, json!([]));
    }

    #[tokio::test]
    async fn gesehenes_steht_einzeln_bis_es_eingetragen_ist() {
        let (_, app) = app("zusammen-gesehen").await;
        let [_, bob, ..] = circle(&app).await;
        // Schon früher Gesehenes zählt nicht, man kann ja noch einmal schauen.
        log(&app, "bob", json!(1), "2025-01-01", Value::Null).await;
        let (_, one) = log(&app, "alice", json!(1), "2026-01-02", json!([bob])).await;
        log(&app, "alice", json!(2), "2026-02-02", json!([bob])).await;
        assert_eq!(open(&app, "bob").await, json!([[2, null, "2026-02-02"], [1, null, "2026-01-02"]]));

        // Bob trägt Staffel 2 mit anderem Tag ein. Nimmt er das zurück, ist das Angebot wieder da.
        let (_, mine) = log(&app, "bob", json!(2), "2026-01-20", Value::Null).await;
        assert_eq!(open(&app, "bob").await, json!([[1, null, "2026-01-02"]]));
        call(&app, "bob", "DELETE", &format!("/api/diary/{mine}"), None).await;
        assert_eq!(open(&app, "bob").await.as_array().unwrap().len(), 2);
        call(&app, "alice", "DELETE", &format!("/api/diary/{one}"), None).await;
        assert_eq!(open(&app, "bob").await, json!([[2, null, "2026-02-02"]]));

        // Hat Bob den Abend schon vorher selbst eingetragen, fragt niemand.
        log(&app, "bob", json!(3), "2026-03-02", Value::Null).await;
        log(&app, "alice", json!(3), "2026-03-02", json!([bob])).await;
        assert_eq!(open(&app, "bob").await, json!([[2, null, "2026-02-02"]]));
    }

    #[tokio::test]
    async fn filme_gehen_auch_selbst_eingetragene_nicht() {
        let (_, app) = app("zusammen-film").await;
        let [_, bob, ..] = circle(&app).await;
        let body = json!({ "kind": "film", "tmdb_id": 949, "minute": 45, "with": [bob] });
        assert_eq!(call(&app, "alice", "PUT", PATH, Some(body)).await.0, 204);
        let offer = first(&app, "bob").await;
        assert_eq!((&offer["title"], &offer["minute"], &offer["season"]), (&json!("Heat"), &json!(45), &json!(null)));
        let (_, own) = call(&app, "alice", "POST", "/api/titles/film", Some(json!({ "title": "Omas Video" }))).await;
        let body = json!({ "kind": "film", "tmdb_id": own["tmdb_id"], "watched_on": "2026-01-02", "with": [bob] });
        assert_eq!(call(&app, "alice", "POST", "/api/diary", Some(body)).await.0, 400);
    }
}
