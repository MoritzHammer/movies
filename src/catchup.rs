//! „Nachtragen“: bekannte Filme und Serien zum Abhaken, die meistbewerteten zuerst. Eingetragen wird wie überall über `diary`.

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use bauhaus_kit::{AppResult, CurrentUser};
use serde::{Deserialize, Serialize};

use crate::{
    discover::{mine, Entry, Row},
    tmdb::{Bar, Kind},
    Movies,
};

/// Bekannt reicht, gut muss es nicht gewesen sein.
const KNOWN: Bar = Bar { rating: "0", votes: "500" };
/// So weit blättert hier niemand. Danach hilft die Suche.
const MAX_PAGE: u32 = 50;

pub fn routes(app: Movies) -> Router {
    Router::new().route("/catchup", get(list)).with_state(app)
}

#[derive(Deserialize)]
struct Page {
    kind: Kind,
    #[serde(default)]
    page: u32,
}

#[derive(Serialize)]
struct Known {
    entries: Vec<Row>,
    more: bool,
}

async fn list(State(app): State<Movies>, user: CurrentUser, Query(Page { kind, page }): Query<Page>) -> AppResult<Json<Known>> {
    let page = page.clamp(1, MAX_PAGE);
    let (found, pages) = app.tmdb.titles_on(kind, &[], false, &[], KNOWN, page).await?;
    let found: Vec<Entry> = found.into_iter().map(|(t, _)| Entry { kind, poster: t.poster, ..Entry::new(t.tmdb_id, t.title, t.year) }).collect();
    Ok(Json(Known { entries: mine(&app, &user, &found).await?, more: page < pages.min(MAX_PAGE) }))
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
        assert_eq!((&shows["entries"][0]["title"], &shows["entries"][0]["kind"], &shows["more"]), (&json!("Breaking Bad"), &json!("serie"), &json!(false)));
    }

    #[tokio::test]
    async fn ohne_tmdb_kommt_eine_klare_meldung() {
        let (_, app) = app_with("nachtragen-ausfall", UNREACHABLE.into()).await;
        assert_eq!(call(&app, "alice", "GET", "/api/catchup?kind=film", None).await.0, 502);
    }
}
