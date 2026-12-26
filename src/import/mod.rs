//! Import aus IMDb und Letterboxd: Datei lesen, zuordnen, Vorschau zeigen, auf Bestätigung übernehmen.
//! Bis dahin liegt alles nur im Speicher, je Nutzer ein Import.

mod lookup;
mod parse;
mod plan;

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex, MutexGuard},
};

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use bauhaus_kit::{db::begin_write, AppError, AppResult, CurrentUser};
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;

use crate::{
    titles,
    tmdb::{Kind, Title},
    Movies,
};
use lookup::Match;
pub use parse::date;
use parse::{File, Name, Parsed, Row, Source};

const MAX_UPLOAD: usize = 20 * 1024 * 1024;

pub fn routes(app: Movies) -> Router {
    Router::new()
        .route("/import", get(status).post(upload).delete(discard).layer(DefaultBodyLimit::max(MAX_UPLOAD)))
        .route("/import/confirm", post(confirm))
        .with_state(app)
}

/// Laufende Importe, nach Nutzer.
#[derive(Clone, Default)]
pub struct Imports(Arc<Mutex<HashMap<i64, Job>>>);

struct Job {
    state: Progress,
    task: AbortHandle,
}

#[derive(Clone)]
enum Progress {
    Running { done: usize, total: usize },
    Failed(String),
    Ready(Arc<Prepared>),
}

struct Prepared {
    parsed: Parsed,
    matches: HashMap<Name, Match>,
}

impl Imports {
    fn jobs(&self) -> MutexGuard<'_, HashMap<i64, Job>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set(&self, user_id: i64, state: Progress) {
        if let Some(job) = self.jobs().get_mut(&user_id) {
            job.state = state;
        }
    }

    fn state(&self, user_id: i64) -> Option<Progress> {
        self.jobs().get(&user_id).map(|j| j.state.clone())
    }

    fn remove(&self, user_id: i64) {
        if let Some(job) = self.jobs().remove(&user_id) {
            job.task.abort();
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Status {
    None,
    Running { done: usize, total: usize },
    Failed { message: String },
    Ready(Preview),
}

#[derive(Serialize)]
struct Preview {
    sources: BTreeSet<Source>,
    new: usize,
    watchlist: usize,
    /// Gehen von der Watchlist, weil inzwischen gesehen.
    seen: usize,
    /// Vorhandene Einträge, die Sterne oder Notiz dazubekommen.
    filled: usize,
    notes: usize,
    ignored: BTreeSet<&'static str>,
    present: usize,
    /// Von Hand Gelöschtes, das auch beim Import wegbleibt.
    removed: usize,
    skipped: usize,
    replaced: Vec<Replaced>,
    unclear: Vec<Unclear>,
    missing: Vec<Name>,
}

#[derive(Serialize)]
struct Replaced {
    title: String,
    before: Option<i64>,
    after: Option<i64>,
}

#[derive(Serialize)]
struct Unclear {
    #[serde(flatten)]
    name: Name,
    candidates: Vec<Title>,
}

/// Auswahl zu einem unklaren Namen. Was fehlt, wird ausgelassen.
#[derive(Deserialize)]
struct Choice {
    name: String,
    year: Option<i64>,
    kind: Kind,
    tmdb_id: i64,
}

#[derive(Deserialize)]
struct Confirm {
    choices: Vec<Choice>,
}

/// Mehrere Dateien kommen hintereinander in einem Stück. files nennt als JSON Name und Größe einer jeden,
/// das spart ein eigenes Paket für Formulare. Ohne die Angabe ist alles eine Datei.
#[derive(Deserialize)]
struct Upload {
    files: Option<String>,
}

#[derive(Deserialize)]
struct Part {
    name: String,
    size: usize,
}

fn split<'a>(parts: &'a [Part], mut body: &'a [u8]) -> AppResult<Vec<File<'a>>> {
    let broken = || AppError::bad("Die Dateien sind nicht vollständig angekommen. Bitte versuch es noch einmal.");
    let mut files = vec![];
    for part in parts {
        let (bytes, rest) = body.split_at_checked(part.size).ok_or_else(broken)?;
        files.push(File { name: &part.name, bytes });
        body = rest;
    }
    if body.is_empty() && !files.is_empty() { Ok(files) } else { Err(broken()) }
}

async fn upload(State(app): State<Movies>, user: CurrentUser, Query(query): Query<Upload>, body: Bytes) -> AppResult<StatusCode> {
    let parts: Vec<Part> = match &query.files {
        Some(files) => serde_json::from_str(files).map_err(|_| AppError::bad("Die Angaben zu den Dateien lassen sich nicht lesen."))?,
        None => vec![Part { name: String::new(), size: body.len() }],
    };
    let parsed = tokio::task::spawn_blocking(move || parse::parse(&split(&parts, &body)?)).await??;
    let mut names: Vec<Name> = vec![];
    let mut known = std::collections::HashSet::new();
    names.extend(parsed.rows.iter().map(|r| r.name.clone()).filter(|n| known.insert(n.clone())));
    let total = names.len();

    app.imports.remove(user.id);
    // Sperre halten, bis der Import eingetragen ist, sonst meldet er sich zu früh.
    let mut jobs = app.imports.jobs();
    let worker = app.clone();
    let task = tokio::spawn(async move {
        let progress = |done| worker.imports.set(user.id, Progress::Running { done, total });
        let state = match lookup::all(&worker, user.id, names, progress).await {
            Ok(matches) => Progress::Ready(Arc::new(Prepared { parsed, matches })),
            Err(err) => {
                tracing::warn!(error = ?err, "import failed");
                Progress::Failed(err.to_string())
            }
        };
        worker.imports.set(user.id, state);
    });
    jobs.insert(user.id, Job { state: Progress::Running { done: 0, total }, task: task.abort_handle() });
    Ok(StatusCode::NO_CONTENT)
}

async fn status(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Status>> {
    Ok(Json(match app.imports.state(user.id) {
        None => Status::None,
        Some(Progress::Running { done, total }) => Status::Running { done, total },
        Some(Progress::Failed(message)) => Status::Failed { message },
        Some(Progress::Ready(prepared)) => Status::Ready(preview(&app, &user, &prepared).await?),
    }))
}

async fn preview(app: &Movies, user: &CurrentUser, prepared: &Prepared) -> AppResult<Preview> {
    let mut db = app.kit.db.acquire().await.map_err(AppError::from)?;
    let plan = plan::plan(&mut db, user.id, &prepared.rows(&HashMap::new())).await?;
    let mut replaced = vec![];
    for r in &plan.replaced {
        let title = sqlx::query_scalar("SELECT title FROM titles WHERE id = ?").bind(r.title_id).fetch_one(&mut *db).await?;
        replaced.push(Replaced { title, before: r.before, after: r.after });
    }
    let (mut unclear, mut missing) = (vec![], vec![]);
    for (name, found) in &prepared.matches {
        match found {
            Match::Sure(_) => {}
            Match::Unclear(candidates) => unclear.push(Unclear { name: name.clone(), candidates: candidates.clone() }),
            Match::Missing => missing.push(name.clone()),
        }
    }
    unclear.sort_by(|a, b| (&a.name.name, a.name.year).cmp(&(&b.name.name, b.name.year)));
    missing.sort_by(|a, b| (&a.name, a.year).cmp(&(&b.name, b.year)));
    Ok(Preview {
        sources: prepared.parsed.rows.iter().map(|r| r.source).collect(),
        new: plan.insert.len() - replaced_inserts(&plan),
        watchlist: plan.watchlist.len(),
        seen: plan.seen.len(),
        filled: plan.fill.len(),
        notes: plan.notes(),
        ignored: prepared.parsed.ignored.clone(),
        present: plan.present,
        removed: plan.removed,
        skipped: prepared.parsed.skipped,
        replaced,
        unclear,
        missing,
    })
}

/// Neue Einträge, die Ersetztes ablösen, zählen in der Vorschau nicht noch einmal als neu.
fn replaced_inserts(plan: &plan::Plan) -> usize {
    plan.insert.iter().filter(|i| plan.replaced.iter().any(|r| r.title_id == i.title_id)).count()
}

impl Prepared {
    /// Zeilen mit bekanntem Titel, ergänzt um die Auswahl des Nutzers.
    fn rows(&self, chosen: &HashMap<&Name, i64>) -> Vec<(i64, &Row)> {
        let title_id = |row: &Row| match self.matches.get(&row.name) {
            Some(Match::Sure(id)) => Some(*id),
            _ => chosen.get(&row.name).copied(),
        };
        self.parsed.rows.iter().filter_map(|r| title_id(r).map(|id| (id, r))).collect()
    }
}

async fn confirm(State(app): State<Movies>, user: CurrentUser, Json(input): Json<Confirm>) -> AppResult<Json<serde_json::Value>> {
    let Some(Progress::Ready(prepared)) = app.imports.state(user.id) else {
        return Err(AppError::Conflict("Der Import ist nicht mehr da. Bitte lade die Datei noch einmal hoch.".into()));
    };
    let mut chosen = HashMap::new();
    for choice in &input.choices {
        let offered = prepared.matches.iter().find(|(name, found)| {
            name.name == choice.name && name.year == choice.year && matches!(found, Match::Unclear(c) if c.iter().any(|t| (t.kind, t.tmdb_id) == (choice.kind, choice.tmdb_id)))
        });
        let (name, _) = offered.ok_or_else(|| AppError::bad("Diese Auswahl gehört nicht zum Import."))?;
        chosen.insert(name, titles::from_tmdb(&app, choice.kind, choice.tmdb_id).await?);
    }
    let rows = prepared.rows(&chosen);

    let mut tx = begin_write(&app.kit.db).await?;
    let plan = plan::plan(&mut tx, user.id, &rows).await?;
    plan.apply(&mut tx, user.id).await?;
    // Titel von IMDb erkennt die nächste Datei an ihrer Nummer.
    for (title_id, row) in rows.iter().filter(|(_, r)| r.name.imdb_id.is_none()) {
        sqlx::query("INSERT INTO import_matches (user_id, name, year, title_id) VALUES (?, ?, ?, ?) ON CONFLICT (user_id, name, year) DO UPDATE SET title_id = excluded.title_id")
            .bind(user.id)
            .bind(&row.name.name)
            .bind(row.name.year.unwrap_or(0))
            .bind(title_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    app.imports.remove(user.id);
    let replaced = replaced_inserts(&plan);
    Ok(Json(serde_json::json!({ "new": plan.insert.len() - replaced, "replaced": plan.replaced.len(), "filled": plan.fill.len(), "watchlist": plan.watchlist.len() })))
}

async fn discard(State(app): State<Movies>, user: CurrentUser) -> StatusCode {
    app.imports.remove(user.id);
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests;
