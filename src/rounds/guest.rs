//! Der Zugang für einen Gast ohne Anmeldung, unter `/ext/film/{token}`. Der Link gilt für eine Suche und höchstens einen
//! Tag. Der Gast sieht den Namen dessen, der ihn eingeladen hat, und die Filme der Runde mit dessen Diensten, sonst nichts.

use std::time::Duration;

use axum::{
    extract::{ConnectInfo, Path, State},
    http::{header, HeaderMap, HeaderName, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use bauhaus_kit::{
    limit::{client_ip, Limit},
    AppError, AppResult,
};
use sha2::{Digest, Sha256};

use super::{begin, cast, halt, load, take_part, Choice, Round, Shown, Stop, Vote, ROUND};
use crate::{Movies, Web};

const PAGE: &str = include_str!("guest.html");
/// Ziehen fragt TMDB, deshalb eine engere Grenze als sonst unter `/ext`.
const DRAWS: Limit = Limit { name: "film-gast", max: 20, window: Duration::from_secs(600) };

pub fn links(app: Movies) -> Router {
    Router::new()
        .route("/film/{token}", get(page))
        .route("/film/{token}/stand", get(show))
        .route("/film/{token}/genres", put(choose))
        .route("/film/{token}/draw", post(draw_now))
        .route("/film/{token}/vote", put(vote))
        .route("/film/{token}/stop", put(stop))
        .route("/film-dateien/{name}", get(file))
        .with_state(app)
}

fn fingerprint(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn purpose(user: i64) -> String {
    format!("film-gast/{user}")
}

/// Ein neuer Link mit 256 Bit Zufall, als Prüfsumme zum Suchen und verschlüsselt zum Wiederanzeigen.
pub(super) async fn new_link(app: &Movies, user: i64) -> AppResult<(String, String)> {
    let token: String = sqlx::query_scalar("SELECT lower(hex(randomblob(32)))").fetch_one(&app.kit.db).await?;
    Ok((fingerprint(&token), app.kit.secrets.seal(&purpose(user), &token)?))
}

pub(super) fn path(app: &Movies, round: &Round) -> Option<String> {
    let token = app.kit.secrets.open(&purpose(round.started_by), round.sealed.as_deref()?).ok()?;
    Some(format!("/ext/film/{token}"))
}

async fn round_of(app: &Movies, token: &str) -> AppResult<Round> {
    let round: Option<Round> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROUND} WHERE hash = ? ORDER BY id DESC LIMIT 1"))).bind(fingerprint(token)).fetch_optional(&app.kit.db).await?;
    round.filter(|r| r.open).ok_or(AppError::NotFound)
}

/// Auch bei einem toten Link dieselbe Seite, den Hinweis schreibt `round-guest.js`.
async fn page(State(app): State<Movies>, Path(token): Path<String>) -> AppResult<Response> {
    let status = match round_of(&app, &token).await {
        Ok(_) => StatusCode::OK,
        Err(AppError::NotFound) => StatusCode::NOT_FOUND,
        Err(err) => return Err(err),
    };
    // no-referrer: Der Link ist das Geheimnis und darf nicht beim Bildserver landen.
    let headers = [(header::REFERRER_POLICY, "no-referrer"), (HeaderName::from_static("x-robots-tag"), "noindex, nofollow")];
    Ok((status, headers, Html(PAGE)).into_response())
}

/// Was die Seite außer dem Kit braucht. Unter `/js` läge es hinter der Anmeldung.
async fn file(Path(name): Path<String>) -> AppResult<Response> {
    let (path, mime) = match name.as_str() {
        "round-guest.js" => ("js/round-guest.js", "text/javascript; charset=utf-8"),
        "round-ui.js" => ("js/round-ui.js", "text/javascript; charset=utf-8"),
        "swipe.js" => ("js/swipe.js", "text/javascript; charset=utf-8"),
        "app.css" => ("app.css", "text/css; charset=utf-8"),
        _ => return Err(AppError::NotFound),
    };
    let file = Web::get(path).ok_or(AppError::NotFound)?;
    Ok(([(header::CONTENT_TYPE, mime)], file.data.into_owned()).into_response())
}

async fn show(State(app): State<Movies>, Path(token): Path<String>) -> AppResult<Json<Shown>> {
    let round = round_of(&app, &token).await?;
    Ok(Json(load(&app, round, None).await?))
}

fn slow_down(app: &Movies, peer: std::net::SocketAddr, headers: &HeaderMap) -> AppResult<()> {
    app.kit.limiter.hit(DRAWS, Some(client_ip(&app.kit.config, peer, headers)))
}

async fn choose(State(app): State<Movies>, Path(token): Path<String>, ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>, headers: HeaderMap, Json(input): Json<Choice>) -> AppResult<StatusCode> {
    slow_down(&app, peer, &headers)?;
    let round = round_of(&app, &token).await?;
    take_part(&app, round, None, input).await
}

async fn draw_now(State(app): State<Movies>, Path(token): Path<String>, ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>, headers: HeaderMap) -> AppResult<StatusCode> {
    slow_down(&app, peer, &headers)?;
    let round = round_of(&app, &token).await?;
    begin(&app, round, None).await
}

async fn vote(State(app): State<Movies>, Path(token): Path<String>, Json(input): Json<Vote>) -> AppResult<StatusCode> {
    let round = round_of(&app, &token).await?;
    cast(&app, round, None, input, None).await
}

async fn stop(State(app): State<Movies>, Path(token): Path<String>, Json(input): Json<Stop>) -> AppResult<StatusCode> {
    let round = round_of(&app, &token).await?;
    halt(&app, round, None, input).await
}
