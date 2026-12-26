//! Kommende Starts: Filme der Watchlist und neue Staffeln eigener Serien, auf Wunsch mit Nachricht am Starttag.

use std::time::Duration;

use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use bauhaus_kit::{AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};

use crate::{ntfy::is_topic, tmdb::Title, Movies};

const EVERY: Duration = Duration::from_secs(30 * 60);
/// Uhrzeit auf dem Server, ab der Nachrichten rausgehen.
const FROM_HOUR: &str = "09";
/// War der Server am Starttag aus, kommt die Nachricht bis so viele Tage später.
const LATE: &str = "-3 days";

pub fn routes(app: Movies) -> Router {
    Router::new().route("/upcoming", get(list)).route("/notices", get(show).put(connect).delete(disconnect)).with_state(app)
}

#[derive(Serialize, sqlx::FromRow)]
struct Start {
    #[serde(flatten)]
    #[sqlx(flatten)]
    title: Title,
    /// kino, digital, start oder staffel
    what: String,
    season: Option<i64>,
    day: String,
    #[serde(skip)]
    title_id: i64,
}

/// Filme nur von der Watchlist, Serien auch, wenn schon etwas davon im Tagebuch steht.
async fn starts(app: &Movies, user_id: i64, from: &str, until: &str) -> AppResult<Vec<Start>> {
    let rows = sqlx::query_as(
        "WITH dates AS (
            SELECT title_id, what, NULL AS season, day FROM title_dates
            UNION ALL SELECT title_id, 'staffel', season, air_date FROM title_seasons WHERE air_date IS NOT NULL)
         SELECT t.kind, t.tmdb_id, t.imdb_id, t.title, t.original_title, t.year, COALESCE(p.path, t.poster) AS poster,
            t.tmdb_rating, t.tmdb_votes, t.seasons, t.runtime, d.what, d.season, d.day, t.id AS title_id
         FROM dates d JOIN titles t ON t.id = d.title_id
         LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = ?1
         WHERE d.day BETWEEN ?2 AND ?3
            AND (EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL)
                OR (t.kind = 'serie' AND EXISTS (SELECT 1 FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL)))
            AND NOT EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?1 AND w.deleted_at IS NULL AND w.state = 'abgebrochen')
         ORDER BY d.day, t.title, d.season, d.what",
    )
    .bind(user_id)
    .bind(from)
    .bind(until)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(rows)
}

async fn today(app: &Movies) -> AppResult<String> {
    Ok(sqlx::query_scalar("SELECT date('now', 'localtime')").fetch_one(&app.kit.db).await?)
}

async fn list(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Start>>> {
    Ok(Json(starts(&app, user.id, &today(&app).await?, "9999-12-31").await?))
}

#[derive(Serialize)]
struct Status {
    /// Steht ein ntfy-Server in der .env?
    available: bool,
    topic: Option<String>,
}

#[derive(Deserialize)]
struct Connect {
    topic: String,
}

async fn show(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Status>> {
    let topic = sqlx::query_scalar("SELECT topic FROM notices WHERE user_id = ?").bind(user.id).fetch_optional(&app.kit.db).await?;
    Ok(Json(Status { available: app.ntfy.is_some(), topic }))
}

/// Schickt erst eine Probe und merkt sich das Thema nur, wenn sie ankam.
async fn connect(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Connect>) -> AppResult<StatusCode> {
    let topic = input.topic.trim();
    if !is_topic(topic) {
        return Err(AppError::bad("Ein Thema hat bis zu 64 Zeichen: Buchstaben ohne Umlaute, Ziffern, - und _."));
    }
    let Some(ntfy) = &app.ntfy else { return Err(AppError::bad("Dafür fehlt NTFY_URL in der .env auf dem Server.")) };
    ntfy.send(topic, "Movies", "Klappt. Hier melde ich mich, wenn etwas von deiner Watchlist startet.").await?;
    sqlx::query("INSERT INTO notices (user_id, topic, since) VALUES (?, ?, date('now', 'localtime')) ON CONFLICT (user_id) DO UPDATE SET topic = excluded.topic")
        .bind(user.id)
        .bind(topic)
        .execute(&app.kit.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn disconnect(State(app): State<Movies>, user: CurrentUser) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM notices WHERE user_id = ?").bind(user.id).execute(&app.kit.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn notify_daily(app: Movies) {
    let mut tick = tokio::time::interval(EVERY);
    loop {
        tick.tick().await;
        let due = sqlx::query_scalar("SELECT strftime('%H', 'now', 'localtime') >= ?").bind(FROM_HOUR).fetch_one(&app.kit.db).await;
        match due {
            Ok(true) => {}
            Ok(false) => continue,
            Err(err) => {
                tracing::warn!(error = ?err, "reading the time failed");
                continue;
            }
        }
        if let Err(err) = notify(&app).await {
            tracing::warn!(error = ?err, "sending notices failed");
        }
    }
}

/// Eine Nachricht je Nutzer mit allem, was heute startet. Klappt das Senden nicht, kommt sie beim nächsten Mal.
async fn notify(app: &Movies) -> AppResult<()> {
    let Some(ntfy) = &app.ntfy else { return Ok(()) };
    let users: Vec<(i64, String, String, String)> = sqlx::query_as("SELECT user_id, topic, MAX(since, date('now', 'localtime', ?)), date('now', 'localtime') FROM notices")
        .bind(LATE)
        .fetch_all(&app.kit.db)
        .await?;
    for (user_id, topic, from, today) in users {
        let sent: Vec<(i64, String, i64)> = sqlx::query_as("SELECT title_id, what, season FROM notices_sent WHERE user_id = ?").bind(user_id).fetch_all(&app.kit.db).await?;
        let mut new = starts(app, user_id, &from, &today).await?;
        new.retain(|s| !sent.iter().any(|(id, what, season)| *id == s.title_id && *what == s.what && *season == s.season.unwrap_or(0)));
        if new.is_empty() {
            continue;
        }
        let lines: Vec<String> = new.iter().map(line).collect();
        if let Err(err) = ntfy.send(&topic, "Jetzt neu", &lines.join("\n")).await {
            tracing::warn!(error = ?err, user_id, "notice not sent");
            continue;
        }
        for start in new {
            sqlx::query("INSERT OR IGNORE INTO notices_sent (user_id, title_id, what, season) VALUES (?, ?, ?, ?)")
                .bind(user_id)
                .bind(start.title_id)
                .bind(start.what)
                .bind(start.season.unwrap_or(0))
                .execute(&app.kit.db)
                .await?;
        }
    }
    Ok(())
}

fn line(start: &Start) -> String {
    let what = match (start.what.as_str(), start.season) {
        ("staffel", Some(season)) => format!("Staffel {season} ist da"),
        ("kino", _) => "im Kino".into(),
        ("digital", _) => "zum Streamen oder Kaufen".into(),
        _ => "erschienen".into(),
    };
    format!("{}: {what}", start.title.title)
}

#[cfg(test)]
mod tests {
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use super::notify;
    use crate::testing::{app, take_messages};

    fn short(list: &Value) -> Vec<String> {
        list.as_array().unwrap().iter().map(|s| format!("{} {} {} {}", s["title"].as_str().unwrap(), s["what"].as_str().unwrap(), s["season"], s["day"].as_str().unwrap())).collect()
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("starts").await;
        // Im Tagebuch reicht bei Serien, Filme müssen auf der Watchlist stehen.
        call(&app, "alice", "POST", "/api/diary", Some(json!({ "kind": "serie", "tmdb_id": 1396, "season": 1, "watched_on": "2026-01-02" }))).await;
        call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 950 }))).await;
        let expected = ["Bald kino null 2998-03-01", "Bald digital null 2998-06-01", "Breaking Bad staffel 6 2999-01-01"];
        assert_eq!(short(&call(&app, "alice", "GET", "/api/upcoming", None).await.1), expected);
        assert_eq!(call(&app, "bob", "GET", "/api/upcoming", None).await, (200, json!([])));
        call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396, "state": "abgebrochen" }))).await;
        assert_eq!(short(&call(&app, "alice", "GET", "/api/upcoming", None).await.1), expected[..2]);

        assert_eq!(call(&app, "alice", "PUT", "/api/notices", Some(json!({ "topic": "alice-movies" }))).await.0, 204);
        assert_eq!(call(&app, "bob", "GET", "/api/notices", None).await.1, json!({ "available": true, "topic": null }));
        assert_eq!(call(&app, "bob", "DELETE", "/api/notices", None).await.0, 204);
        assert_eq!(call(&app, "alice", "GET", "/api/notices", None).await.1["topic"], "alice-movies");
    }

    #[tokio::test]
    async fn nachricht_kommt_einmal_am_starttag() {
        let (movies, app) = app("starts-nachricht").await;
        for user in ["alice", "bob"] {
            call(&app, user, "POST", "/api/watchlist", Some(json!({ "kind": "film", "tmdb_id": 950 }))).await;
        }
        call(&app, "alice", "PUT", "/api/notices", Some(json!({ "topic": "nur-einmal" }))).await;
        assert_eq!(take_messages("nur-einmal").len(), 1);
        notify(&movies).await.unwrap();
        assert!(take_messages("nur-einmal").is_empty());

        // Vor dem Einschalten Gestartetes ist keine Nachricht wert.
        let set = async |day: &str| {
            sqlx::query("UPDATE title_dates SET day = date('now', 'localtime', ?) WHERE what = 'kino'").bind(day).execute(&movies.kit.db).await.unwrap();
        };
        set("-1 day").await;
        notify(&movies).await.unwrap();
        assert!(take_messages("nur-einmal").is_empty());
        set("+0 days").await;
        notify(&movies).await.unwrap();
        notify(&movies).await.unwrap();
        assert_eq!(take_messages("nur-einmal"), ["Jetzt neu|Bald: im Kino"]);
    }

    #[tokio::test]
    async fn abgelehntes_thema_wird_nicht_gemerkt() {
        let (_, app) = app("starts-thema").await;
        for (topic, status) in [("mit leerzeichen", 400), ("", 400), ("https://boese.example", 400), ("verboten", 502)] {
            assert_eq!(call(&app, "alice", "PUT", "/api/notices", Some(json!({ "topic": topic }))).await.0, status, "{topic}");
        }
        assert_eq!(call(&app, "alice", "GET", "/api/notices", None).await.1["topic"], Value::Null);
    }
}
