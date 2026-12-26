//! Jellyfin mit dem eigenen Konto: was ein Nutzer dort gesehen hat und was es dort gibt.
//! Der Server gehört oft jemand anderem. Deshalb wird nur gelesen, und nur, wenn der Nutzer gerade hier ist.

mod client;

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use bauhaus_kit::{config::var, db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::{tmdb::Kind, Movies};
use client::{Failure, Jellyfin, Play, Session};

/// So lange gilt, was dort gesehen wurde.
const PLAYS: Duration = Duration::from_secs(60 * 60);
/// So lange gilt, was es dort gibt.
const LIBRARY: Duration = Duration::from_secs(20 * 60 * 60);
/// Pause nach einem Fehler.
const PAUSE: Duration = Duration::from_secs(5 * 60);
const EXPIRED: &str = "Deine Anmeldung bei Jellyfin gilt nicht mehr. Bitte verbinde dich neu.";

type Answer = Result<Arc<Vec<Play>>, String>;

/// Was über einen Nutzer nur im Speicher steht.
#[derive(Default)]
struct Recent {
    plays: Option<(Instant, Answer)>,
    /// Letzter Versuch, den Bestand zu holen, der misslang.
    failed: Option<(Instant, String)>,
}

pub struct Accounts {
    server: Jellyfin,
    /// Je Nutzer eine Sperre, die während der Anfrage bleibt. So fragen zwei Ansichten nicht doppelt.
    recent: Mutex<HashMap<i64, Arc<Mutex<Recent>>>>,
    limits: [Duration; 3],
}

impl Accounts {
    /// Ohne `JELLYFIN_URL` fehlt alles rund um Jellyfin. `JELLYFIN_CACHE_SECONDS` ist nur für Tests gedacht.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        let cache = var("JELLYFIN_CACHE_SECONDS").map(|s| s.parse().map(Duration::from_secs)).transpose()?;
        Ok(Jellyfin::from_env()?.map(|server| Self::new(server, cache)))
    }

    /// cache ersetzt alle Fristen und ist nur für Tests gedacht.
    fn new(server: Jellyfin, cache: Option<Duration>) -> Self {
        Self { server, recent: Mutex::default(), limits: [PLAYS, LIBRARY, PAUSE].map(|limit| cache.unwrap_or(limit)) }
    }

    #[cfg(test)]
    pub fn test(url: &str) -> Self {
        Self::new(Jellyfin::new(url).unwrap(), None)
    }

    async fn recent(&self, user: &CurrentUser) -> Arc<Mutex<Recent>> {
        self.recent.lock().await.entry(user.id).or_default().clone()
    }
}

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/jellyfin", get(state).post(connect).delete(disconnect))
        .route("/jellyfin/sync", post(sync))
        .route("/jellyfin/watchlist", get(watchlist))
        .with_state(app)
}

/// Ohne `name` ist der Nutzer nicht verbunden.
#[derive(Default, Serialize, sqlx::FromRow)]
struct Status {
    name: Option<String>,
    library_at: Option<String>,
    films: i64,
    shows: i64,
    /// Die Anmeldung gilt dort nicht mehr.
    expired: bool,
    #[sqlx(skip)]
    problem: Option<String>,
}

// Ohne `Debug`, damit das Passwort nicht aus Versehen im Log landet.
#[derive(Deserialize)]
struct Login {
    username: String,
    password: String,
}

#[derive(Serialize, sqlx::FromRow)]
struct Found {
    kind: Kind,
    tmdb_id: i64,
}

#[derive(Serialize)]
struct Overview {
    connected: bool,
    titles: Vec<Found>,
    problem: Option<String>,
}

/// Leer heißt: nicht eingerichtet.
async fn state(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Option<Status>>> {
    match &app.jellyfin {
        Some(_) => Ok(Json(Some(status(&app, &user).await?))),
        None => Ok(Json(None)),
    }
}

async fn status(app: &Movies, user: &CurrentUser) -> AppResult<Status> {
    let known: Option<Status> = sqlx::query_as(
        "SELECT name, library_at, token IS NULL AS expired, (SELECT COUNT(*) FROM jellyfin_titles t WHERE t.user_id = a.user_id AND kind = 'film') AS films,
            (SELECT COUNT(*) FROM jellyfin_titles t WHERE t.user_id = a.user_id AND kind = 'serie') AS shows
         FROM jellyfin_accounts a WHERE user_id = ?",
    )
    .bind(user.id)
    .fetch_optional(&app.kit.db)
    .await?;
    let Some(mut status) = known else { return Ok(Status::default()) };
    status.problem = match &app.jellyfin {
        _ if status.expired => Some(EXPIRED.into()),
        Some(accounts) => accounts.recent(user).await.lock().await.failed.as_ref().map(|(_, text)| text.clone()),
        None => None,
    };
    Ok(status)
}

/// Die gültige Anmeldung dieses Nutzers.
async fn session(app: &Movies, user: &CurrentUser) -> AppResult<Option<Session>> {
    Ok(sqlx::query_as("SELECT account_id, device, token FROM jellyfin_accounts WHERE user_id = ? AND token IS NOT NULL").bind(user.id).fetch_optional(&app.kit.db).await?)
}

pub async fn connected(app: &Movies, user: &CurrentUser) -> AppResult<bool> {
    Ok(sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM jellyfin_accounts WHERE user_id = ?)").bind(user.id).fetch_one(&app.kit.db).await?)
}

/// Das Passwort geht einmal an Jellyfin und wird nirgends behalten.
async fn connect(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Login>) -> AppResult<Json<Status>> {
    let accounts = app.jellyfin.as_ref().ok_or(AppError::NotFound)?;
    let username = input.username.trim();
    if username.is_empty() || username.len() > 200 || input.password.len() > 500 {
        return Err(AppError::bad("Bitte gib deinen Namen und dein Passwort bei Jellyfin ein."));
    }
    let device: String = sqlx::query_scalar("SELECT lower(hex(randomblob(16)))").fetch_one(&app.kit.db).await?;
    let (new, name) = accounts.server.login(device, username, &input.password).await.map_err(|failure| match failure {
        Failure::Rejected => AppError::bad("Name oder Passwort stimmt nicht."),
        other => AppError::Upstream(explain(other).into()),
    })?;
    let recent = accounts.recent(&user).await;
    let mut recent = recent.lock().await;
    let old = session(&app, &user).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM jellyfin_accounts WHERE user_id = ?").bind(user.id).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO jellyfin_accounts (user_id, account_id, name, device, token) VALUES (?, ?, ?, ?, ?)")
        .bind(user.id)
        .bind(&new.account_id)
        .bind(name)
        .bind(&new.device)
        .bind(&new.token)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    *recent = Recent::default();
    if let Some(old) = old {
        log_out(accounts, &old).await;
    }
    refresh_library(&app, accounts, &user, &mut recent).await?;
    drop(recent);
    Ok(Json(status(&app, &user).await?))
}

async fn disconnect(State(app): State<Movies>, user: CurrentUser) -> AppResult<StatusCode> {
    let accounts = app.jellyfin.as_ref().ok_or(AppError::NotFound)?;
    let recent = accounts.recent(&user).await;
    let mut recent = recent.lock().await;
    let old = session(&app, &user).await?;
    sqlx::query("DELETE FROM jellyfin_accounts WHERE user_id = ?").bind(user.id).execute(&app.kit.db).await?;
    *recent = Recent::default();
    if let Some(old) = old {
        log_out(accounts, &old).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Klappt das Abmelden nicht, ist der Token hier trotzdem weg.
async fn log_out(accounts: &Accounts, session: &Session) {
    if let Err(failure) = accounts.server.logout(session).await {
        tracing::warn!(?failure, "jellyfin logout failed");
    }
}

/// Holt sofort alles neu, auf ausdrücklichen Wunsch.
async fn sync(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Status>> {
    let accounts = app.jellyfin.as_ref().ok_or(AppError::NotFound)?;
    let recent = accounts.recent(&user).await;
    let mut recent = recent.lock().await;
    *recent = Recent::default();
    refresh_library(&app, accounts, &user, &mut recent).await?;
    drop(recent);
    Ok(Json(status(&app, &user).await?))
}

/// Was von der eigenen Watchlist es dort gibt. Klemmt Jellyfin, gilt der letzte Stand.
async fn watchlist(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Overview>> {
    let Some(accounts) = &app.jellyfin else { return Ok(Json(Overview { connected: false, titles: vec![], problem: None })) };
    let recent = accounts.recent(&user).await;
    let mut recent = recent.lock().await;
    let [_, limit, pause] = accounts.limits;
    let old: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM jellyfin_accounts WHERE user_id = ? AND (library_at IS NULL OR unixepoch(library_at) + ? <= unixepoch()))")
        .bind(user.id)
        .bind(limit.as_secs() as i64)
        .fetch_one(&app.kit.db)
        .await?;
    if old && recent.failed.as_ref().is_none_or(|(at, _)| at.elapsed() >= pause) {
        refresh_library(&app, accounts, &user, &mut recent).await?;
    }
    drop(recent);
    let titles = sqlx::query_as(
        "SELECT t.kind, t.tmdb_id FROM watchlist w JOIN titles t ON t.id = w.title_id
         JOIN jellyfin_titles j ON j.user_id = w.user_id AND j.kind = t.kind AND j.tmdb_id = t.tmdb_id
         WHERE w.user_id = ? AND w.deleted_at IS NULL ORDER BY t.id",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?;
    let status = status(&app, &user).await?;
    Ok(Json(Overview { connected: status.name.is_some(), titles, problem: status.problem }))
}

/// Ersetzt den Bestand. Ein Fehler bleibt stehen, bis es wieder klappt, und ändert am alten Bestand nichts.
async fn refresh_library(app: &Movies, accounts: &Accounts, user: &CurrentUser, recent: &mut Recent) -> AppResult<()> {
    let Some(session) = session(app, user).await? else { return Ok(()) };
    let found = match accounts.server.library(&session).await {
        Ok(found) => found,
        Err(failure) => {
            recent.failed = Some((Instant::now(), note(app, user, failure).await?));
            return Ok(());
        }
    };
    let rows: Vec<_> = found.into_iter().collect();
    let mut tx = begin_write(&app.kit.db).await?;
    sqlx::query("DELETE FROM jellyfin_titles WHERE user_id = ?").bind(user.id).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO jellyfin_titles (user_id, kind, tmdb_id) SELECT ?, value ->> 0, value ->> 1 FROM json_each(?)")
        .bind(user.id)
        .bind(serde_json::to_string(&rows)?)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE jellyfin_accounts SET library_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE user_id = ?").bind(user.id).execute(&mut *tx).await?;
    tx.commit().await?;
    recent.failed = None;
    Ok(())
}

/// Ein Satz für die Oberfläche. Einen abgelehnten Token vergisst die App, damit sie nicht weiter damit anklopft.
async fn note(app: &Movies, user: &CurrentUser, failure: Failure) -> AppResult<String> {
    if failure == Failure::Rejected {
        sqlx::query("UPDATE jellyfin_accounts SET token = NULL WHERE user_id = ?").bind(user.id).execute(&app.kit.db).await?;
    }
    Ok(explain(failure).into())
}

fn explain(failure: Failure) -> &'static str {
    match failure {
        Failure::Rejected => EXPIRED,
        Failure::Blocked => "Jellyfin lässt dein Konto gerade nicht zu.",
        Failure::Down => "Jellyfin ist gerade nicht erreichbar.",
    }
}

/// Was dieser Nutzer dort gesehen hat. Leer heißt: nicht verbunden. Der Fehler ist ein Satz für die Oberfläche.
pub async fn plays(app: &Movies, user: &CurrentUser) -> AppResult<Option<Answer>> {
    let Some(accounts) = &app.jellyfin else { return Ok(None) };
    if !connected(app, user).await? {
        return Ok(None);
    }
    let recent = accounts.recent(user).await;
    let mut recent = recent.lock().await;
    let Some(session) = session(app, user).await? else { return Ok(Some(Err(EXPIRED.into()))) };
    let [fresh, _, pause] = accounts.limits;
    if let Some((at, answer)) = &recent.plays {
        if at.elapsed() < if answer.is_ok() { fresh } else { pause } {
            return Ok(Some(answer.clone()));
        }
    }
    let answer = match accounts.server.plays(&session).await {
        Ok(plays) => Ok(Arc::new(plays)),
        Err(failure) => Err(note(app, user, failure).await?),
    };
    recent.plays = Some((Instant::now(), answer.clone()));
    Ok(Some(answer))
}

/// Gibt es den Titel dort, nach dem letzten Stand? Fragt nicht nach.
pub async fn has(app: &Movies, user: &CurrentUser, kind: Kind, tmdb_id: i64) -> AppResult<bool> {
    if app.jellyfin.is_none() {
        return Ok(false);
    }
    Ok(sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM jellyfin_titles WHERE user_id = ? AND kind = ? AND tmdb_id = ?)")
        .bind(user.id)
        .bind(kind)
        .bind(tmdb_id)
        .fetch_one(&app.kit.db)
        .await?)
}

#[cfg(test)]
mod tests;
