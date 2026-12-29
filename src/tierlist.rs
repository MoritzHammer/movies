//! Film-Tierlist: Namen der Ränge und eigene Reihenfolge, je Nutzer und Jahr. Welche Filme dazugehören, rechnet der Browser aus dem Tagebuch.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use bauhaus_kit::{AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use sqlx::types::Json as Stored;

use crate::Movies;

const RANKS: usize = 5;
const MAX_NAME: usize = 30;
const MAX_FILMS: usize = 20_000;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/tierlist/{year}", get(load).put(save)).with_state(app)
}

#[derive(Default, Serialize, Deserialize)]
struct Tierlist {
    /// Bester Rang zuerst. Ein leerer Name heißt: der vorgegebene.
    names: Vec<String>,
    /// Leer heißt: nach Sternen.
    layout: Vec<Vec<i64>>,
    removed: Vec<i64>,
}

/// Jahr 0 steht für alle Jahre. Für ein neues Jahr gelten die zuletzt vergebenen Namen weiter.
async fn load(State(app): State<Movies>, user: CurrentUser, Path(year): Path<i64>) -> AppResult<Json<Tierlist>> {
    type Row = (Stored<Vec<String>>, Stored<Vec<Vec<i64>>>, Stored<Vec<i64>>, bool);
    let row: Option<Row> = sqlx::query_as(
        "SELECT names, layout, removed, year = ? AS own FROM tierlists WHERE user_id = ? ORDER BY own DESC, updated_at DESC LIMIT 1",
    )
    .bind(year)
    .bind(user.id)
    .fetch_optional(&app.kit.db)
    .await?;
    Ok(Json(match row {
        Some((names, layout, removed, true)) => Tierlist { names: names.0, layout: layout.0, removed: removed.0 },
        Some((names, ..)) => Tierlist { names: names.0, ..Tierlist::default() },
        None => Tierlist::default(),
    }))
}

async fn save(State(app): State<Movies>, user: CurrentUser, Path(year): Path<i64>, Json(input): Json<Tierlist>) -> AppResult<StatusCode> {
    if year != 0 && !(1900..=9999).contains(&year) {
        return Err(AppError::bad("Dieses Jahr gibt es nicht."));
    }
    if input.names.len() != RANKS || !matches!(input.layout.len(), 0 | RANKS) {
        return Err(AppError::bad("Eine Tierlist hat genau fünf Ränge."));
    }
    if input.layout.iter().map(Vec::len).sum::<usize>() + input.removed.len() > MAX_FILMS {
        return Err(AppError::bad("Das sind zu viele Filme."));
    }
    let names: Vec<String> = input.names.iter().map(|n| n.trim().chars().take(MAX_NAME).collect()).collect();
    sqlx::query(
        "INSERT INTO tierlists (user_id, year, names, layout, removed) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (user_id, year) DO UPDATE SET names = excluded.names, layout = excluded.layout, removed = excluded.removed, updated_at = excluded.updated_at",
    )
    .bind(user.id)
    .bind(year)
    .bind(Stored(names))
    .bind(Stored(input.layout))
    .bind(Stored(input.removed))
    .execute(&app.kit.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::call;
    use serde_json::{json, Value};

    use crate::testing::app;

    async fn put(app: &Router, user: &str, year: i64, body: Value) -> u16 {
        call(app, user, "PUT", &format!("/api/tierlist/{year}"), Some(body)).await.0
    }

    async fn load(app: &Router, user: &str, year: i64) -> Value {
        call(app, user, "GET", &format!("/api/tierlist/{year}"), None).await.1
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer darf nichts sehen und nichts ändern.
    #[tokio::test]
    async fn zweiter_nutzer_kommt_nicht_an_fremde_daten() {
        let (_, app) = app("tierlist").await;
        let empty = json!({ "names": [], "layout": [], "removed": [] });
        let alice = json!({ "names": ["Top", "", "", "", ""], "layout": [[949, -1], [], [], [], [603]], "removed": [7] });
        assert_eq!(put(&app, "alice", 2026, alice.clone()).await, 204);
        assert_eq!(load(&app, "bob", 2026).await, empty);
        assert_eq!(load(&app, "bob", 2025).await, empty);
        let bob = json!({ "names": ["Bob", "", "", "", ""], "layout": [], "removed": [] });
        assert_eq!(put(&app, "bob", 2026, bob.clone()).await, 204);
        assert_eq!(load(&app, "alice", 2026).await, alice);
        assert_eq!(load(&app, "bob", 2026).await, bob);
    }

    #[tokio::test]
    async fn jedes_jahr_hat_seine_reihenfolge_die_namen_wandern_mit() {
        let (_, app) = app("tierlist-jahre").await;
        let list = |name: &str, id: i64| json!({ "names": [name, "", "", "", ""], "layout": [[id], [], [], [], []], "removed": [] });
        assert_eq!(put(&app, "alice", 2025, list("Alt", 1)).await, 204);
        assert_eq!(put(&app, "alice", 0, list("  Neu  ", 2)).await, 204);
        assert_eq!(load(&app, "alice", 2025).await, list("Alt", 1));
        assert_eq!(load(&app, "alice", 0).await, list("Neu", 2));
        assert_eq!(load(&app, "alice", 2026).await, json!({ "names": ["Neu", "", "", "", ""], "layout": [], "removed": [] }));

        assert_eq!(put(&app, "alice", 2025, list(&"ä".repeat(40), 3)).await, 204);
        assert_eq!(load(&app, "alice", 2025).await, list(&"ä".repeat(30), 3));
    }

    #[tokio::test]
    async fn unpassendes_wird_abgelehnt() {
        let (_, app) = app("tierlist-pruefung").await;
        let names = ["", "", "", "", ""];
        assert_eq!(put(&app, "alice", 12, json!({ "names": names, "layout": [], "removed": [] })).await, 400);
        assert_eq!(put(&app, "alice", 2026, json!({ "names": ["A"], "layout": [], "removed": [] })).await, 400);
        assert_eq!(put(&app, "alice", 2026, json!({ "names": names, "layout": [[1]], "removed": [] })).await, 400);
        assert_eq!(put(&app, "alice", 2026, json!({ "names": names, "layout": [], "removed": vec![1; 20_001] })).await, 400);
        assert_eq!(load(&app, "alice", 2026).await["names"], json!([]));
    }
}
