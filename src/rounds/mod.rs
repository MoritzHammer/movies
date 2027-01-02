//! „Finde Film“ und „Finde Serie“, in einer Gruppe, mit einem Gast oder allein: Jeder wählt Genres, dann wischt jeder für
//! sich durch dieselben Titel, und am Ende steht eine Liste mit dem, was mehrere sehen wollen. Wer was gewählt hat, erfährt niemand, und wie
//! oft ein Film gewollt ist, erst, wer selbst fertig ist.
//!
//! „Bis zum Match“ hat kein festes Ende: Es kommen Filme nach, bis alle zu demselben Ja sagen (`settle`), dann ist für alle Schluss.
//!
//! Nach jedem Film kann man aufhören. Mit anderen bleibt das Ja oder Nein für spätere
//! Runden gespeichert (`decisions`), allein nicht, denn da zählt die Stimmung.
//!
//! `draw` sucht die Filme aus, `guest` ist der Zugang ohne Anmeldung über einen Link.

mod decisions;
mod draw;
mod guest;

use std::collections::HashSet;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};

use crate::{
    discover::{self, genre_names},
    diary::found,
    groups,
    tmdb::{plain_name, Kind, Title},
    Movies,
};
pub use guest::links;

/// So lange läuft eine Runde höchstens. Der Link für einen Gast und die Suche allein gelten einen Tag.
const GROUP_AGE: &str = "+7 days";
const OWN_AGE: &str = "+1 day";
const MAX_GENRES: usize = 20;
/// So viele Filme kann eine Runde haben.
const SIZES: [i64; 4] = [10, 20, 30, 50];
/// „Bis zum Match“ holt so viele Filme auf einmal, sobald jemand nur noch `FEW` vor sich hat, und höchstens `MOST` insgesamt.
const BATCH: i64 = 20;
const FEW: i64 = 5;
const MOST: i64 = 200;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/rounds", post(start))
        .route("/rounds/guest", get(guest_round))
        .route("/rounds/{id}", get(show).delete(end))
        .route("/rounds/{id}/genres", put(choose))
        .route("/rounds/{id}/draw", post(draw_now))
        .route("/rounds/{id}/vote", put(vote))
        .route("/rounds/{id}/stop", put(stop))
        .with_state(app.clone())
        .merge(decisions::routes(app))
}

#[derive(Clone, sqlx::FromRow)]
struct Round {
    id: i64,
    group_id: Option<i64>,
    started_by: i64,
    kind: Kind,
    /// Zu zweit mit einem Gast. Ohne Gruppe und ohne Gast sucht man allein.
    guest: bool,
    sealed: Option<String>,
    buy: bool,
    size: i64,
    until_match: bool,
    /// Was jemand schon gesehen hat, fehlt.
    unseen: bool,
    drawn: bool,
    open: bool,
}

const ROUND: &str = "SELECT id, group_id, started_by, kind, hash IS NOT NULL AS guest, sealed, buy, size, until_match, unseen, drawn_at IS NOT NULL AS drawn, ended_at IS NULL AND expires_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now') AS open FROM rounds";

impl Round {
    fn alone(&self) -> bool {
        self.group_id.is_none() && !self.guest
    }
}

/// Jemand, der zur Runde gehört. `seat` ist seine Zeile in `round_people` und fehlt, bis er Genres gewählt hat.
#[derive(Clone, sqlx::FromRow)]
struct Member {
    /// Leer beim Gast.
    user_id: Option<i64>,
    name: String,
    seat: Option<i64>,
    genres: Option<String>,
    stopped: Option<bool>,
}

impl Member {
    fn wishes(&self) -> AppResult<Option<Vec<i64>>> {
        Ok(self.genres.as_deref().map(serde_json::from_str).transpose()?)
    }
}

/// Eine Gruppe, die gerade sucht und auf den Nutzer wartet.
#[derive(Serialize, sqlx::FromRow)]
pub struct Waiting {
    id: i64,
    kind: Kind,
    group: String,
    /// Wer angefangen hat.
    started_by: String,
}

#[derive(Serialize)]
struct Group {
    id: i64,
    name: String,
}

#[derive(Serialize)]
struct Shown {
    id: i64,
    kind: Kind,
    group: Option<Group>,
    alone: bool,
    /// Pfad für den Gast, nur für den, der ihn eingeladen hat.
    link: Option<String>,
    started_by: String,
    /// Der Betrachter hat angefangen und bestimmt, wie viele Filme es sind und ob Leihen und Kaufen zählt.
    starter: bool,
    buy: bool,
    size: i64,
    sizes: [i64; 4],
    /// Gesucht wird, bis alle zu demselben Film Ja sagen.
    until_match: bool,
    /// Nur Ungesehenes. Was davon wer kennt, erfährt niemand.
    unseen: bool,
    /// Dieser Film ist es, und damit ist für alle Schluss.
    match_id: Option<i64>,
    genres: Vec<discover::Genre>,
    /// Die Filme stehen fest.
    drawn: bool,
    /// Alle, die dazugehören, der Betrachter zuerst.
    people: Vec<Person>,
    /// Die eigenen Genres. Fehlt, solange der Betrachter nicht mitmacht.
    mine: Option<Vec<i64>>,
    /// Niemand hat Dienste gewählt, also kann alles Mögliche dabei sein.
    anywhere: bool,
    films: Vec<Film>,
}

/// Was von einer Runde bleibt, wenn sie vorbei ist: der Weg zur nächsten.
#[derive(Serialize)]
struct Over {
    over: bool,
    group_id: Option<i64>,
    next: Option<i64>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Page {
    Open(Box<Shown>),
    Over(Over),
}

#[derive(Serialize)]
struct Person {
    name: String,
    me: bool,
    /// Macht mit.
    picked: bool,
    /// Hat alle Filme durch.
    done: bool,
}

#[derive(Serialize)]
struct Film {
    #[serde(flatten)]
    title: Title,
    imdb: Option<f64>,
    /// Steht auf der eigenen Watchlist.
    listed: bool,
    places: Vec<Place>,
    /// Wo man ihn leihen oder kaufen kann, nur wenn das zählt.
    shops: Vec<String>,
    /// Die eigene Stimme.
    vote: Option<bool>,
    /// So viele von denen, die fertig sind, wollen ihn sehen. Erst sichtbar, wenn der Betrachter selbst fertig ist.
    yes: Option<usize>,
    /// Ein früheres Match, nach dem weitergesucht wurde.
    matched_before: bool,
}

/// Ein Dienst, bei dem der Film läuft, und wer von den anderen ihn hat.
#[derive(Serialize)]
struct Place {
    name: String,
    mine: bool,
    others: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Offer {
    id: i64,
    name: String,
    /// Nur gegen Leihen oder Kaufen.
    buy: bool,
}

#[derive(Deserialize)]
struct Start {
    kind: Kind,
    group_id: Option<i64>,
    /// Ohne Gruppe und ohne Gast sucht man allein.
    #[serde(default)]
    guest: bool,
    /// Die Runde, die dafür endet. Läuft schon eine andere, bleibt es bei der.
    replaces: Option<i64>,
}

#[derive(Deserialize)]
struct Choice {
    genres: Vec<i64>,
    /// Das zählt nur von dem, der angefangen hat.
    buy: Option<bool>,
    size: Option<i64>,
    until_match: Option<bool>,
    unseen: Option<bool>,
}

#[derive(Deserialize)]
struct Vote {
    tmdb_id: i64,
    /// Leer nimmt die Stimme zurück.
    yes: Option<bool>,
}

#[derive(Deserialize)]
struct Stop {
    /// `false` heißt: doch weiterwischen.
    stopped: bool,
}

/// Die laufende Runde einer Gruppe. Ob der Nutzer sie sehen darf, prüft der Aufrufer.
pub async fn open_in(app: &Movies, group_id: i64) -> AppResult<Option<i64>> {
    Ok(sqlx::query_scalar("SELECT id FROM rounds WHERE group_id = ? AND ended_at IS NULL AND expires_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now')").bind(group_id).fetch_optional(&app.kit.db).await?)
}

async fn open_with_guest(app: &Movies, user: &CurrentUser) -> AppResult<Option<i64>> {
    Ok(sqlx::query_scalar("SELECT id FROM rounds WHERE hash IS NOT NULL AND started_by = ? AND ended_at IS NULL AND expires_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now')").bind(user.id).fetch_optional(&app.kit.db).await?)
}

/// Wo der Nutzer noch Genres wählen oder Filme durchsehen muss. Für „Neu für dich“ und den Hinweis über der Sammlung.
pub async fn waiting(app: &Movies, user: &CurrentUser) -> AppResult<Vec<Waiting>> {
    Ok(sqlx::query_as(
        "SELECT r.id, r.kind, g.name AS \"group\", COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS started_by
         FROM rounds r JOIN groups g ON g.id = r.group_id AND g.deleted_at IS NULL
         JOIN group_members m ON m.group_id = g.id AND m.user_id = ?1 AND m.joined_at IS NOT NULL AND m.left_at IS NULL
         JOIN users u ON u.id = r.started_by LEFT JOIN round_people p ON p.round_id = r.id AND p.user_id = ?1
         WHERE r.ended_at IS NULL AND r.expires_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
            AND (p.id IS NULL OR NOT p.stopped AND NOT EXISTS (SELECT 1 FROM round_films f WHERE f.round_id = r.id AND f.matched = 1) AND EXISTS (SELECT 1 FROM round_films f WHERE f.round_id = r.id AND NOT EXISTS (SELECT 1 FROM round_votes v WHERE v.person_id = p.id AND v.tmdb_id = f.tmdb_id)))
         ORDER BY r.created_at DESC, r.id DESC",
    )
    .bind(user.id)
    .fetch_all(&app.kit.db)
    .await?)
}

/// Die Runde, wenn sie dem Nutzer gehört oder er in der Gruppe zugesagt hat. Eine Einladung reicht nicht.
async fn round_of(app: &Movies, user: &CurrentUser, id: i64) -> AppResult<Round> {
    let round: Round = sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROUND} WHERE id = ?"))).bind(id).fetch_optional(&app.kit.db).await?.ok_or(AppError::NotFound)?;
    let allowed = match round.group_id {
        Some(group) => groups::group_of(app, user, group).await?.joined,
        None => round.started_by == user.id,
    };
    if allowed { Ok(round) } else { Err(AppError::NotFound) }
}

fn still_open(round: Round) -> AppResult<Round> {
    if round.open { Ok(round) } else { Err(AppError::bad("Diese Suche ist schon vorbei.")) }
}

/// Alle, die zur Runde gehören: die Gruppe, oder wer eingeladen hat und sein Gast. Wer die Gruppe verlässt, zählt nicht mehr.
async fn members(app: &Movies, round: &Round) -> AppResult<Vec<Member>> {
    let (who, id) = match round.group_id {
        Some(group) => ("JOIN group_members m ON m.user_id = u.id AND m.group_id = ?2 AND m.joined_at IS NOT NULL AND m.left_at IS NULL", group),
        None => ("WHERE u.id = ?2", round.started_by),
    };
    let mut members: Vec<Member> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT u.id AS user_id, COALESCE(NULLIF(TRIM(u.display_name), ''), u.username) AS name, p.id AS seat, p.genres, p.stopped
         FROM users u LEFT JOIN round_people p ON p.round_id = ?1 AND p.user_id = u.id {who} ORDER BY name COLLATE NOCASE, u.id"
    )))
    .bind(round.id)
    .bind(id)
    .fetch_all(&app.kit.db)
    .await?;
    if round.guest {
        let seat: Option<(i64, String, bool)> = sqlx::query_as("SELECT id, genres, stopped FROM round_people WHERE round_id = ? AND user_id IS NULL").bind(round.id).fetch_optional(&app.kit.db).await?;
        let (seat, genres, stopped) = seat.map_or((None, None, None), |(seat, genres, stopped)| (Some(seat), Some(genres), Some(stopped)));
        members.push(Member { user_id: None, name: "Gast".into(), seat, genres, stopped });
    }
    Ok(members)
}

/// Nutzer und Dienst aller, die mitmachen. IPTV hat bei TMDB keine Nummer und zählt hier nicht.
async fn services(app: &Movies, round: &Round) -> AppResult<Vec<(i64, i64)>> {
    Ok(sqlx::query_as("SELECT s.user_id, s.provider_id FROM services s JOIN round_people p ON p.user_id = s.user_id AND p.round_id = ? WHERE s.provider_id > 0 ORDER BY s.provider_id, s.user_id").bind(round.id).fetch_all(&app.kit.db).await?)
}

#[derive(sqlx::FromRow)]
struct FilmRow {
    #[sqlx(flatten)]
    title: Title,
    imdb: Option<f64>,
    offers: String,
    matched: i64,
    listed: bool,
}

/// `viewer` ist leer beim Gast.
async fn load(app: &Movies, round: Round, viewer: Option<i64>) -> AppResult<Shown> {
    let mut members = members(app, &round).await?;
    members.sort_by_key(|m| m.user_id != viewer);
    let taking_part: HashSet<i64> = members.iter().filter(|m| m.seat.is_some()).filter_map(|m| m.user_id).collect();
    let services: Vec<(i64, i64)> = services(app, &round).await?.into_iter().filter(|(user, _)| taking_part.contains(user)).collect();
    let rows: Vec<FilmRow> = sqlx::query_as(
        "SELECT r.kind, f.tmdb_id, NULL AS imdb_id, f.title, f.original_title, f.year, COALESCE(c.path, f.poster) AS poster, f.tmdb_rating, f.tmdb_votes,
            NULL AS seasons, f.runtime, f.overview, f.genres, f.imdb, f.offers, f.matched,
            EXISTS (SELECT 1 FROM watchlist w WHERE w.title_id = t.id AND w.user_id = ?2 AND w.deleted_at IS NULL) AS listed
         FROM round_films f JOIN rounds r ON r.id = f.round_id LEFT JOIN titles t ON t.kind = r.kind AND t.tmdb_id = f.tmdb_id LEFT JOIN poster_choices c ON c.title_id = t.id AND c.user_id = ?2
         WHERE f.round_id = ?1 ORDER BY f.position",
    )
    .bind(round.id)
    .bind(viewer)
    .fetch_all(&app.kit.db)
    .await?;
    let votes: Vec<(i64, i64, bool)> = sqlx::query_as("SELECT person_id, tmdb_id, yes FROM round_votes WHERE round_id = ?").bind(round.id).fetch_all(&app.kit.db).await?;
    let match_id = rows.iter().find(|r| r.matched == 1).map(|r| r.title.tmdb_id);
    let through = |seat: i64| votes.iter().filter(|(voter, ..)| *voter == seat).count() == rows.len();
    let finished: HashSet<i64> = members.iter().filter(|m| round.drawn && m.seat.is_some_and(|seat| match_id.is_some() || m.stopped == Some(true) || through(seat))).filter_map(|m| m.seat).collect();
    let me = members.iter().find(|m| m.user_id == viewer).ok_or(AppError::NotFound)?.clone();
    let my_end = me.seat.is_some_and(|seat| finished.contains(&seat));

    let place = |offer: &Offer| {
        let has = |user: Option<i64>| user.is_some_and(|user| services.contains(&(user, offer.id)));
        let others = members.iter().filter(|m| m.user_id != viewer && has(m.user_id)).map(|m| m.name.clone()).collect();
        Place { name: plain_name(&offer.name).into(), mine: has(viewer), others }
    };
    let film = |row: FilmRow| -> AppResult<Film> {
        let id = row.title.tmdb_id;
        let offers: Vec<Offer> = serde_json::from_str(&row.offers)?;
        let mut places: Vec<Place> = offers.iter().filter(|o| !o.buy).map(place).filter(|p| p.mine || !p.others.is_empty()).collect();
        places.sort_by_key(|p| !p.mine);
        Ok(Film {
            vote: votes.iter().find(|(voter, film, _)| Some(*voter) == me.seat && *film == id).map(|(.., yes)| *yes),
            yes: my_end.then(|| votes.iter().filter(|(voter, film, yes)| *yes && *film == id && finished.contains(voter)).count()),
            shops: if round.buy { offers.into_iter().filter(|o| o.buy).map(|o| o.name).collect() } else { vec![] },
            title: row.title,
            imdb: row.imdb,
            listed: row.listed,
            matched_before: row.matched == 2,
            places,
        })
    };
    // Wer noch nicht mitmacht, bekommt die Filme erst danach.
    let films = if me.seat.is_some() { rows.into_iter().map(film).collect::<AppResult<_>>()? } else { vec![] };
    let group = match round.group_id {
        Some(id) => Some(Group { id, name: sqlx::query_scalar("SELECT name FROM groups WHERE id = ?").bind(id).fetch_one(&app.kit.db).await? }),
        None => None,
    };
    Ok(Shown {
        id: round.id,
        kind: round.kind,
        group,
        alone: round.alone(),
        link: if viewer == Some(round.started_by) { guest::path(app, &round) } else { None },
        started_by: sqlx::query_scalar("SELECT COALESCE(NULLIF(TRIM(display_name), ''), username) FROM users WHERE id = ?").bind(round.started_by).fetch_one(&app.kit.db).await?,
        starter: viewer == Some(round.started_by),
        buy: round.buy,
        size: round.size,
        sizes: SIZES,
        until_match: round.until_match,
        unseen: round.unseen,
        match_id,
        genres: discover::genres(round.kind),
        drawn: round.drawn,
        anywhere: services.is_empty() && !round.buy,
        mine: me.wishes()?,
        people: members.iter().map(|m| Person { name: m.name.clone(), me: m.user_id == viewer, picked: m.seat.is_some(), done: m.seat.is_some_and(|s| finished.contains(&s)) }).collect(),
        films,
    })
}

async fn show(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<Json<Page>> {
    let round = round_of(&app, &user, id).await?;
    if round.open {
        return Ok(Json(Page::Open(Box::new(load(&app, round, Some(user.id)).await?))));
    }
    let next = match round.group_id {
        Some(group) => open_in(&app, group).await?,
        None if round.guest => open_with_guest(&app, &user).await?,
        None => None,
    };
    Ok(Json(Page::Over(Over { over: true, group_id: round.group_id, next })))
}

/// Die laufende Runde mit einem Gast, damit man sie wiederfindet.
async fn guest_round(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Option<i64>>> {
    Ok(Json(open_with_guest(&app, &user).await?))
}

#[derive(Serialize)]
struct Started {
    id: i64,
}

/// Beginnt eine Runde. Haben zwei gleichzeitig getippt, landen beide in derselben.
async fn start(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Start>) -> AppResult<Json<Started>> {
    if let Some(group) = input.group_id {
        let group = groups::group_of(&app, &user, group).await?;
        if !group.joined {
            return Err(AppError::NotFound);
        }
        if group.members < 2 {
            return Err(AppError::bad("Dafür müssen mindestens zwei in der Gruppe sein."));
        }
    }
    let guest = input.guest && input.group_id.is_none();
    let fresh = if guest { Some(guest::new_link(&app, user.id).await?) } else { None };
    let mut tx = begin_write(&app.kit.db).await?;
    let old: Option<(i64, Option<String>, Option<String>, bool)> = sqlx::query_as(
        "SELECT id, hash, sealed, expires_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now') FROM rounds WHERE ended_at IS NULL AND CASE WHEN ?1 IS NULL THEN group_id IS NULL AND started_by = ?2 AND (hash IS NOT NULL) = ?3 ELSE group_id = ?1 END",
    )
    .bind(input.group_id)
    .bind(user.id)
    .bind(guest)
    .fetch_optional(&mut *tx)
    .await?;
    let mut link = fresh;
    if let Some((id, hash, sealed, open)) = old {
        // Allein beginnt man immer neu.
        if open && input.replaces != Some(id) && (guest || input.group_id.is_some()) {
            return Ok(Json(Started { id }));
        }
        sqlx::query("UPDATE rounds SET ended_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?").bind(id).execute(&mut *tx).await?;
        // Der Gast bleibt mit seinem Link dabei, wenn es gleich weitergeht.
        if let (true, Some(hash), Some(sealed)) = (open, hash, sealed) {
            link = Some((hash, sealed));
        }
    }
    let (hash, sealed) = link.unzip();
    let id = sqlx::query_scalar("INSERT INTO rounds (group_id, started_by, kind, hash, sealed, expires_at) VALUES (?, ?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?)) RETURNING id")
        .bind(input.group_id)
        .bind(user.id)
        .bind(input.kind)
        .bind(hash)
        .bind(sealed)
        .bind(if input.group_id.is_some() { GROUP_AGE } else { OWN_AGE })
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(Started { id }))
}

/// Beendet eine Runde mit einem Gast. Sein Link führt danach ins Leere.
async fn end(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE rounds SET ended_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND started_by = ? AND hash IS NOT NULL AND ended_at IS NULL").bind(id).bind(user.id).execute(&app.kit.db).await?;
    found(done.rows_affected())
}

async fn choose(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Json(input): Json<Choice>) -> AppResult<StatusCode> {
    let round = still_open(round_of(&app, &user, id).await?)?;
    take_part(&app, round, Some(user.id), input).await
}

async fn draw_now(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let round = still_open(round_of(&app, &user, id).await?)?;
    begin(&app, round, Some(user.id)).await
}

async fn vote(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Json(input): Json<Vote>) -> AppResult<StatusCode> {
    let round = still_open(round_of(&app, &user, id).await?)?;
    cast(&app, round, Some(user.id), input).await
}

/// Mitmachen und sagen, worauf man Lust hat. Sobald alle gewählt haben, stehen die Filme fest.
/// Wer danach dazukommt, sieht dieselben Filme, seine Genres ändern daran nichts mehr.
async fn take_part(app: &Movies, mut round: Round, viewer: Option<i64>, input: Choice) -> AppResult<StatusCode> {
    if input.genres.len() > MAX_GENRES || input.genres.iter().any(|g| genre_names(round.kind).iter().all(|(known, _)| known != g)) {
        return Err(AppError::bad("Diese Genres gibt es nicht."));
    }
    if input.size.is_some_and(|size| !SIZES.contains(&size)) {
        return Err(AppError::bad("So viele Filme gehen nicht."));
    }
    sqlx::query("INSERT INTO round_people (round_id, user_id, genres) VALUES (?, ?, ?) ON CONFLICT (round_id, COALESCE(user_id, 0)) DO UPDATE SET genres = excluded.genres")
        .bind(round.id)
        .bind(viewer)
        .bind(serde_json::to_string(&input.genres)?)
        .execute(&app.kit.db)
        .await?;
    if viewer == Some(round.started_by) && !round.drawn {
        round.buy = input.buy.unwrap_or(round.buy);
        round.unseen = input.unseen.unwrap_or(round.unseen);
        // Allein gibt es kein Match.
        round.until_match = input.until_match.unwrap_or(round.until_match) && !round.alone();
        round.size = if round.until_match { BATCH } else { input.size.unwrap_or(round.size) };
        sqlx::query("UPDATE rounds SET buy = ?, size = ?, until_match = ?, unseen = ? WHERE id = ? AND drawn_at IS NULL").bind(round.buy).bind(round.size).bind(round.until_match).bind(round.unseen).bind(round.id).execute(&app.kit.db).await?;
    }
    if !round.drawn && members(app, &round).await?.iter().all(|m| m.seat.is_some()) {
        draw::draw(app, &round).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Nicht auf die anderen warten. Steht „Bis zum Match“ an und läuft schon, kommen hier weitere Filme nach.
async fn begin(app: &Movies, round: Round, viewer: Option<i64>) -> AppResult<StatusCode> {
    let Some(seat) = members(app, &round).await?.iter().find(|m| m.user_id == viewer).and_then(|m| m.seat) else {
        return Err(AppError::bad("Wähle zuerst deine Genres."));
    };
    let more = round.until_match && {
        let (all, voted): (i64, i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM round_films WHERE round_id = ?), (SELECT COUNT(*) FROM round_votes WHERE person_id = ?)").bind(round.id).bind(seat).fetch_one(&app.kit.db).await?;
        all < MOST && all - voted <= FEW
    };
    if !round.drawn || more {
        draw::draw(app, &round).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn seat_of(app: &Movies, round: &Round, viewer: Option<i64>) -> AppResult<i64> {
    let seat: Option<i64> = sqlx::query_scalar("SELECT id FROM round_people WHERE round_id = ? AND user_id IS ?").bind(round.id).bind(viewer).fetch_optional(&app.kit.db).await?;
    seat.ok_or(AppError::NotFound)
}

async fn cast(app: &Movies, round: Round, viewer: Option<i64>, input: Vote) -> AppResult<StatusCode> {
    let seat = seat_of(app, &round, viewer).await?;
    let mut tx = begin_write(&app.kit.db).await?;
    // Ein anderer war schneller, und es gibt schon ein Match. Diese Stimme käme zu spät.
    if sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM round_films WHERE round_id = ? AND matched = 1)").bind(round.id).fetch_one(&mut *tx).await? {
        return Ok(StatusCode::NO_CONTENT);
    }
    let genres: Option<Option<String>> = sqlx::query_scalar("SELECT genres FROM round_films WHERE round_id = ? AND tmdb_id = ?").bind(round.id).bind(input.tmdb_id).fetch_optional(&mut *tx).await?;
    let genres = genres.ok_or(AppError::NotFound)?;
    match input.yes {
        Some(yes) => sqlx::query("INSERT OR REPLACE INTO round_votes (round_id, tmdb_id, person_id, yes) VALUES (?, ?, ?, ?)").bind(round.id).bind(input.tmdb_id).bind(seat).bind(yes),
        None => sqlx::query("DELETE FROM round_votes WHERE tmdb_id = ? AND person_id = ?").bind(input.tmdb_id).bind(seat),
    }
    .execute(&mut *tx)
    .await?;
    // Von einem Gast bleibt nichts, und allein auch nicht.
    if let Some(user) = viewer.filter(|_| !round.alone()) {
        decisions::remember(&mut tx, user, round.kind, input.tmdb_id, input.yes, genres).await?;
    }
    tx.commit().await?;
    settle(app, &round).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Sucht bei „Bis zum Match“ einen Film, zu dem alle Ja gesagt haben, mindestens zwei. Wer aufgehört hat, zählt nur, soweit er abgestimmt hat.
async fn settle(app: &Movies, round: &Round) -> AppResult<()> {
    if !round.until_match {
        return Ok(());
    }
    let seats: Vec<i64> = members(app, round).await?.iter().filter_map(|m| m.seat).collect();
    sqlx::query(
        "UPDATE round_films SET matched = 1 WHERE round_id = ?1 AND NOT EXISTS (SELECT 1 FROM round_films WHERE round_id = ?1 AND matched = 1) AND tmdb_id = (
            SELECT f.tmdb_id FROM round_films f JOIN round_people p ON p.round_id = f.round_id AND p.id IN (SELECT value FROM json_each(?2))
            LEFT JOIN round_votes v ON v.person_id = p.id AND v.tmdb_id = f.tmdb_id
            WHERE f.round_id = ?1 AND f.matched = 0 GROUP BY f.tmdb_id HAVING TOTAL(v.yes) >= 2 AND MIN(COALESCE(v.yes, p.stopped)) = 1 ORDER BY f.position LIMIT 1)",
    )
    .bind(round.id)
    .bind(serde_json::to_string(&seats)?)
    .execute(&app.kit.db)
    .await?;
    Ok(())
}

async fn stop(State(app): State<Movies>, user: CurrentUser, Path(id): Path<i64>, Json(input): Json<Stop>) -> AppResult<StatusCode> {
    let round = still_open(round_of(&app, &user, id).await?)?;
    halt(&app, round, Some(user.id), input).await
}

/// Aufhören, bevor alle Filme durch sind, oder doch weitermachen. Was noch offen ist, zählt für niemanden.
/// Nach einem Match geht es mit dem Weitermachen für alle weiter.
async fn halt(app: &Movies, round: Round, viewer: Option<i64>, input: Stop) -> AppResult<StatusCode> {
    let seat = seat_of(app, &round, viewer).await?;
    sqlx::query("UPDATE round_people SET stopped = ? WHERE id = ?").bind(input.stopped).bind(seat).execute(&app.kit.db).await?;
    if input.stopped {
        settle(app, &round).await?;
    } else {
        sqlx::query("UPDATE round_films SET matched = 2 WHERE round_id = ? AND matched = 1").bind(round.id).execute(&app.kit.db).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
