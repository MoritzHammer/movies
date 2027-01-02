//! Export als CSV: alles zum Aufheben und eine Datei, die Letterboxd annimmt.

use std::collections::HashSet;

use axum::{
    extract::State,
    http::header,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use bauhaus_kit::{AppResult, CurrentUser};

use crate::{own::is_own, Movies};

pub fn routes(app: Movies) -> Router {
    Router::new().route("/export/movies.csv", get(everything)).route("/export/letterboxd.csv", get(letterboxd)).with_state(app)
}

type Cells = Vec<Option<String>>;

fn file(name: &str, head: &[&str], rows: impl Iterator<Item = Cells>, mut csv: csv::Writer<Vec<u8>>) -> AppResult<Response> {
    csv.write_record(head).map_err(anyhow::Error::from)?;
    for row in rows {
        csv.write_record(row.iter().map(|c| c.as_deref().unwrap_or(""))).map_err(anyhow::Error::from)?;
    }
    let bytes = csv.into_inner().map_err(|e| anyhow::anyhow!("{e}"))?;
    let headers = [
        (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
        (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        (header::CACHE_CONTROL, "no-store".into()),
    ];
    Ok((headers, bytes).into_response())
}

/// Halbe Sterne: 9 wird zu 4.5, wie Letterboxd es schreibt.
fn stars(rating: Option<i64>) -> Option<String> {
    rating.map(|r| (r as f64 / 2.0).to_string())
}

#[derive(sqlx::FromRow)]
struct Row {
    list: String,
    kind: String,
    title: String,
    original_title: String,
    year: Option<i64>,
    season: Option<i64>,
    date: String,
    rating: Option<i64>,
    note: Option<String>,
    tmdb_id: i64,
    imdb_id: Option<String>,
    episode: Option<i64>,
    minute: Option<i64>,
    priority: Option<i64>,
}

async fn everything(State(app): State<Movies>, user: CurrentUser) -> AppResult<Response> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT 'Tagebuch' AS list, t.kind, t.title, t.original_title, t.year, v.season, CASE WHEN v.before_year IS NULL THEN v.watched ELSE 'vor ' || v.before_year END AS date, v.rating, v.note, t.tmdb_id, t.imdb_id, NULL AS episode, NULL AS minute, r.priority
         FROM viewings v JOIN titles t ON t.id = v.title_id LEFT JOIN rewatches r ON r.title_id = t.id AND r.user_id = v.user_id WHERE v.user_id = ?1 AND v.deleted_at IS NULL
         UNION ALL
         SELECT CASE WHEN w.started_at IS NULL THEN 'Watchlist' WHEN w.state = 'pausiert' THEN 'Pausiert' WHEN w.state = 'abgebrochen' THEN 'Abgebrochen' ELSE 'Schaue ich gerade' END, t.kind, t.title, t.original_title, t.year, at.at_season, substr(w.created_at, 1, 10), NULL, NULL, t.tmdb_id, t.imdb_id, at.at_episode, at.at_minute, CASE WHEN w.started_at IS NULL THEN w.priority END
         FROM watchlist w JOIN titles t ON t.id = w.title_id LEFT JOIN positions at ON at.watchlist_id = w.id WHERE w.user_id = ?1 AND w.deleted_at IS NULL
         UNION ALL
         SELECT 'Watchlist ' || y.year, t.kind, t.title, t.original_title, t.year, NULL, substr(y.added_at, 1, 10), NULL, NULL, t.tmdb_id, t.imdb_id, NULL, NULL, NULL
         FROM year_list y JOIN titles t ON t.id = y.title_id WHERE y.user_id = ?1 AND y.deleted_at IS NULL
         ORDER BY 1, 7 DESC",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let head = ["Liste", "Art", "Titel", "Originaltitel", "Jahr", "Staffel", "Datum", "Sterne", "Notiz", "TMDB", "IMDb", "Folge", "Minute", "Priorität"];
    let cells = rows.into_iter().map(|r| {
        let number = |n: Option<i64>| n.map(|n| n.to_string());
        vec![
            Some(r.list), Some(r.kind), Some(r.title), Some(r.original_title), number(r.year), number(r.season),
            Some(r.date), stars(r.rating), r.note, Some(r.tmdb_id).filter(|&id| !is_own(id)).map(|id| id.to_string()), r.imdb_id,
            number(r.episode), number(r.minute), number(r.priority),
        ]
    });
    file("movies.csv", &head, cells, csv::Writer::from_writer(vec![]))
}

/// Nur Filme von TMDB, und nur, was dort noch nicht steht. Notizen bleiben hier, sie wären dort öffentlich.
async fn letterboxd(State(app): State<Movies>, user: CurrentUser) -> AppResult<Response> {
    let rows: Vec<(i64, Option<String>, String, Option<i64>, Option<i64>, String, bool)> = sqlx::query_as(
        "SELECT t.tmdb_id, t.imdb_id, t.original_title, t.year, v.rating, v.watched, COALESCE(v.source LIKE 'letterboxd%', FALSE)
            OR EXISTS (SELECT 1 FROM letterboxd_entries e WHERE e.viewing_id = v.id AND e.user_id = v.user_id)
         FROM viewings v JOIN titles t ON t.id = v.title_id
         WHERE v.user_id = ? AND v.deleted_at IS NULL AND t.kind = 'film' AND t.owner_id IS NULL ORDER BY v.watched_on, v.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let mut seen = HashSet::new();
    let mut cells = vec![];
    for (tmdb_id, imdb_id, title, year, rating, date, from_there) in rows {
        let again = !seen.insert(tmdb_id);
        // Ohne genauen Tag gilt der Film dort nur als gesehen und kommt nicht ins Tagebuch.
        let date = Some(date).filter(|d| d.len() == 10);
        if !from_there {
            let again = date.as_ref().map(|_| again.to_string());
            cells.push(vec![Some(tmdb_id.to_string()), imdb_id, Some(title), year.map(|y| y.to_string()), stars(rating), date, again]);
        }
    }
    // Letterboxd erwartet Anführungszeichen im Text mit einem Schrägstrich davor.
    let writer = csv::WriterBuilder::new().double_quote(false).escape(b'\\').from_writer(vec![]);
    file("letterboxd.csv", &["tmdbID", "imdbID", "Title", "Year", "Rating", "WatchedDate", "Rewatch"], cells.into_iter(), writer)
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, Router};
    use bauhaus_kit::testing::call;
    use serde_json::json;
    use tower::ServiceExt as _;

    use crate::testing::app;

    async fn text(app: &Router, user: &str, path: &str) -> String {
        let mut req = Request::get(path).header("remote-user", user).body(Body::empty()).unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 4000))));
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        String::from_utf8(axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer sieht nichts davon.
    #[tokio::test]
    async fn export_enthaelt_nur_eigenes() {
        let (movies, app) = app("export").await;
        for (user, kind, id, season, date, rating, note) in [
            ("alice", "film", 949, None, "2025-01-02", Some(9), Some("Kino, \"Loge\"")),
            ("alice", "film", 949, None, "2026-01-02", None, None),
            ("alice", "serie", 1396, Some(2), "2026-01-03", Some(10), None),
            ("bob", "film", 949, None, "2020-01-01", Some(1), None),
        ] {
            let body = json!({ "kind": kind, "tmdb_id": id, "season": season, "watched_on": date, "rating": rating, "note": note });
            assert_eq!(call(&app, user, "POST", "/api/diary", Some(body)).await.0, 201);
        }
        call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396 }))).await;
        call(&app, "alice", "PUT", "/api/watchlist/priority", Some(json!({ "kind": "serie", "tmdb_id": 1396, "priority": 8 }))).await;
        sqlx::query("UPDATE titles SET original_title = 'The \"Heat\"' WHERE tmdb_id = 949").execute(&movies.kit.db).await.unwrap();
        sqlx::query("UPDATE watchlist SET created_at = '2026-01-05T10:00:00Z'").execute(&movies.kit.db).await.unwrap();

        assert_eq!(
            text(&app, "alice", "/api/export/movies.csv").await,
            "Liste,Art,Titel,Originaltitel,Jahr,Staffel,Datum,Sterne,Notiz,TMDB,IMDb,Folge,Minute,Priorität\n\
             Tagebuch,serie,Breaking Bad,Breaking Bad,2008,2,2026-01-03,5,,1396,tt0903747,,,\n\
             Tagebuch,film,Heat,\"The \"\"Heat\"\"\",1995,,2026-01-02,,,949,tt0113277,,,\n\
             Tagebuch,film,Heat,\"The \"\"Heat\"\"\",1995,,2025-01-02,4.5,\"Kino, \"\"Loge\"\"\",949,tt0113277,,,\n\
             Watchlist,serie,Breaking Bad,Breaking Bad,2008,,2026-01-05,,,1396,tt0903747,,,8\n"
        );
        assert_eq!(
            text(&app, "alice", "/api/export/letterboxd.csv").await,
            "tmdbID,imdbID,Title,Year,Rating,WatchedDate,Rewatch\n\
             949,tt0113277,\"The \\\"Heat\\\"\",1995,4.5,2025-01-02,false\n\
             949,tt0113277,\"The \\\"Heat\\\"\",1995,,2026-01-02,true\n"
        );
        call(&app, "alice", "POST", "/api/watchlist", Some(json!({ "kind": "serie", "tmdb_id": 1396, "state": "pausiert" }))).await;
        call(&app, "alice", "PUT", "/api/watchlist/position", Some(json!({ "kind": "serie", "tmdb_id": 1396, "season": 3, "episode": 5, "minute": 23 }))).await;
        assert!(text(&app, "alice", "/api/export/movies.csv").await.contains("\nPausiert,serie,Breaking Bad,Breaking Bad,2008,3,2026-01-05,,,1396,tt0903747,5,23,\n"));
        sqlx::query("UPDATE viewings SET source = 'letterboxd' WHERE watched_on = '2025-01-02'").execute(&movies.kit.db).await.unwrap();
        assert_eq!(text(&app, "alice", "/api/export/letterboxd.csv").await.lines().count(), 2);
    }

    /// Ohne genauen Tag bleibt das Datum leer. Letterboxd merkt sich den Film dann nur als gesehen.
    #[tokio::test]
    async fn nachgetragenes_bekommt_kein_erfundenes_datum() {
        let (_, app) = app("export-nachgetragen").await;
        for date in ["2024", ""] {
            call(&app, "alice", "POST", "/api/diary", Some(json!({ "kind": "film", "tmdb_id": 949, "watched_on": date }))).await;
        }
        let all = text(&app, "alice", "/api/export/movies.csv").await;
        assert!(all.contains(",1995,,2024,,,949,") && all.contains(",1995,,,,,949,"), "{all}");
        let letterboxd = text(&app, "alice", "/api/export/letterboxd.csv").await;
        assert!(letterboxd.lines().skip(1).all(|l| l == "949,tt0113277,Heat,1995,,,"), "{letterboxd}");
    }
}
