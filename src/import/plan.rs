//! Entscheidet, was ein Import ändert. Vorschau und Übernahme nutzen denselben Weg.
//!
//! Regeln: Was schon da ist, bleibt. Letterboxd ersetzt nur, was von IMDb kam. IMDb legt nur an,
//! was noch gar nicht im Tagebuch steht. Von Hand Eingetragenes wird nie geändert.

use std::collections::{BTreeMap, HashMap, HashSet};

use bauhaus_kit::AppResult;
use sqlx::SqliteConnection;

use super::parse::{Row, Source, What};

#[derive(Debug, Clone, sqlx::FromRow)]
struct Existing {
    id: i64,
    title_id: i64,
    watched_on: String,
    rating: Option<i64>,
    source: Option<String>,
    import_key: Option<String>,
}

impl Existing {
    /// Was Letterboxd ersetzen darf: IMDb immer, die eigene Bewertung ohne Tag nur durch einen Tagebucheintrag.
    fn replaceable(&self, by_viewing: bool) -> bool {
        match self.source.as_deref() {
            Some("imdb") => true,
            Some("letterboxd-film") => by_viewing,
            _ => false,
        }
    }
}

#[derive(Debug)]
pub struct Insert {
    pub title_id: i64,
    pub date: String,
    pub rating: Option<i64>,
    pub source: &'static str,
    pub key: String,
}

#[derive(Debug)]
pub struct Replaced {
    pub title_id: i64,
    pub before: Option<i64>,
    pub after: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub insert: Vec<Insert>,
    pub remove: Vec<i64>,
    pub replaced: Vec<Replaced>,
    pub watchlist: Vec<(i64, String)>,
    pub present: usize,
}

pub async fn plan(db: &mut SqliteConnection, user_id: i64, source: Source, rows: &[(i64, &Row)]) -> AppResult<Plan> {
    let existing: Vec<Existing> = sqlx::query_as("SELECT id, title_id, watched_on, rating, source, import_key FROM viewings WHERE user_id = ? AND deleted_at IS NULL")
        .bind(user_id)
        .fetch_all(&mut *db)
        .await?;
    let listed: Vec<i64> = sqlx::query_scalar("SELECT title_id FROM watchlist WHERE user_id = ? AND deleted_at IS NULL").bind(user_id).fetch_all(&mut *db).await?;

    let mut by_title: HashMap<i64, Vec<Existing>> = HashMap::new();
    for e in existing {
        by_title.entry(e.title_id).or_default().push(e);
    }
    let mut groups: BTreeMap<i64, Vec<&Row>> = BTreeMap::new();
    for (title_id, row) in rows.iter().filter(|(_, r)| r.what != What::Watchlist) {
        groups.entry(*title_id).or_default().push(row);
    }
    let mut plan = Plan::default();
    for (&title_id, rows) in &groups {
        let have = by_title.get(&title_id).map_or(&[][..], Vec::as_slice);
        match source {
            Source::Imdb => imdb(&mut plan, title_id, rows, have),
            Source::Letterboxd => letterboxd(&mut plan, title_id, rows, have),
        }
    }
    let mut listed: HashSet<i64> = listed.into_iter().collect();
    for (title_id, row) in rows.iter().filter(|(_, r)| r.what == What::Watchlist) {
        let seen = by_title.contains_key(title_id) || groups.contains_key(title_id);
        if seen || !listed.insert(*title_id) {
            plan.present += 1;
        } else {
            plan.watchlist.push((*title_id, row.date.clone()));
        }
    }
    Ok(plan)
}

/// IMDb kennt je Titel nur eine Bewertung, keine Sichtungen.
fn imdb(plan: &mut Plan, title_id: i64, rows: &[&Row], have: &[Existing]) {
    plan.present += rows.len();
    if let (true, Some(row)) = (have.is_empty(), rows.first()) {
        plan.present -= 1;
        plan.insert.push(Insert { title_id, date: row.date.clone(), rating: row.rating, source: "imdb", key: row.key.clone() });
    }
}

fn letterboxd(plan: &mut Plan, title_id: i64, rows: &[&Row], have: &[Existing]) {
    let viewings: Vec<&&Row> = rows.iter().filter(|r| r.what == What::Viewing).collect();
    let by_viewing = !viewings.is_empty();
    let (old, kept): (Vec<&Existing>, Vec<&Existing>) = have.iter().partition(|e| e.replaceable(by_viewing));
    let has_key = |row: &Row| have.iter().any(|e| e.import_key.as_deref() == Some(&row.key));
    let from = plan.insert.len();

    if by_viewing {
        let mut keys = HashSet::new();
        for row in viewings {
            let same_day = kept.iter().any(|e| e.watched_on == row.date);
            if has_key(row) || same_day || !keys.insert(&row.key) {
                plan.present += 1;
            } else {
                plan.insert.push(Insert { title_id, date: row.date.clone(), rating: row.rating, source: "letterboxd", key: row.key.clone() });
            }
        }
        // Zwei Namen für denselben Film: Die Bewertung ohne Tag bringt nichts Neues.
        plan.present += rows.iter().filter(|r| r.what == What::Marked).count();
    } else if let Some(row) = rows.first() {
        plan.present += rows.len();
        if !has_key(row) && kept.is_empty() {
            plan.present -= 1;
            // Ein echtes Sehdatum fehlt auf beiden Seiten. Das frühere liegt näher daran.
            let date = old.iter().map(|e| &e.watched_on).chain([&row.date]).min().unwrap_or(&row.date).clone();
            plan.insert.push(Insert { title_id, date, rating: row.rating, source: "letterboxd-film", key: row.key.clone() });
        }
    }

    if old.is_empty() || plan.insert.len() == from {
        return;
    }
    let before = old.iter().find_map(|e| e.rating);
    let new = &mut plan.insert[from..];
    // Ohne Bewertung bei Letterboxd geht die von IMDb nicht verloren.
    if new.iter().all(|i| i.rating.is_none()) && kept.iter().all(|e| e.rating.is_none()) {
        if let Some(last) = new.iter_mut().max_by(|a, b| a.date.cmp(&b.date)) {
            last.rating = before;
        }
    }
    let after = new.iter().filter(|i| i.rating.is_some()).max_by(|a, b| a.date.cmp(&b.date)).and_then(|i| i.rating);
    plan.replaced.push(Replaced { title_id, before, after });
    plan.remove.extend(old.iter().map(|e| e.id));
}

impl Plan {
    pub async fn apply(&self, db: &mut SqliteConnection, user_id: i64) -> AppResult<()> {
        for id in &self.remove {
            sqlx::query("UPDATE viewings SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ?")
                .bind(id)
                .bind(user_id)
                .execute(&mut *db)
                .await?;
        }
        for new in &self.insert {
            // Gleiche Kennung gibt es hier nur bei Gelöschtem. Es kommt mit dem Stand aus der Datei zurück.
            sqlx::query(
                "INSERT INTO viewings (user_id, title_id, watched_on, rating, source, import_key) VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (user_id, import_key) WHERE import_key IS NOT NULL DO UPDATE SET deleted_at = NULL, title_id = excluded.title_id,
                    watched_on = excluded.watched_on, rating = excluded.rating, source = excluded.source",
            )
            .bind(user_id)
            .bind(new.title_id)
            .bind(&new.date)
            .bind(new.rating)
            .bind(new.source)
            .bind(&new.key)
            .execute(&mut *db)
            .await?;
        }
        for (title_id, date) in &self.watchlist {
            sqlx::query(
                "INSERT INTO watchlist (user_id, title_id, created_at) VALUES (?, ?, ? || 'T12:00:00Z')
                 ON CONFLICT (user_id, title_id) DO UPDATE SET deleted_at = NULL, created_at = excluded.created_at",
            )
            .bind(user_id)
            .bind(title_id)
            .bind(date)
            .execute(&mut *db)
            .await?;
        }
        Ok(())
    }
}
