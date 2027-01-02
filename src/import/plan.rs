//! Entscheidet, was ein Import ändert. Vorschau und Übernahme nutzen denselben Weg.
//!
//! Regeln: Was schon da ist, bleibt. Letterboxd ersetzt nur, was von IMDb kam. IMDb legt nur an,
//! was noch gar nicht im Tagebuch steht. Kommen die Dateien von Letterboxd nacheinander, ergänzt jede,
//! was den Einträgen von dort noch fehlt. Von Hand Eingetragenes wird nie geändert.

use std::collections::{BTreeMap, HashMap, HashSet};

use bauhaus_kit::AppResult;
use sqlx::SqliteConnection;

use super::parse::{Row, Source, What};
use crate::corrections::Rules;

#[derive(Debug, Clone, sqlx::FromRow)]
struct Existing {
    id: i64,
    title_id: i64,
    watched_on: String,
    /// Der späteste Tag, an dem es gewesen sein kann. Bei einem genauen Tag derselbe.
    seen_by: String,
    rating: Option<i64>,
    note: Option<String>,
    source: Option<String>,
    import_key: Option<String>,
}

impl Existing {
    fn from_letterboxd(&self) -> bool {
        self.source.as_deref().is_some_and(|s| s.starts_with("letterboxd"))
    }

    /// Derselbe Tag, oder nachgetragen ohne genauen Tag und der Tag passt dazu.
    fn covers(&self, date: &String) -> bool {
        self.watched_on <= *date && *date <= self.seen_by
    }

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
    pub note: Option<String>,
    pub source: &'static str,
    pub key: String,
}

#[derive(Debug)]
pub struct Replaced {
    pub title_id: i64,
    pub before: Option<i64>,
    pub after: Option<i64>,
}

/// Sterne oder Notiz, die einem Eintrag von Letterboxd noch fehlen.
#[derive(Debug)]
pub struct Fill {
    id: i64,
    rating: Option<i64>,
    note: Option<String>,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub insert: Vec<Insert>,
    pub fill: Vec<Fill>,
    pub remove: Vec<i64>,
    pub replaced: Vec<Replaced>,
    pub watchlist: Vec<(i64, String)>,
    /// Titel, die von der Watchlist gehen, weil sie seit dem Vormerken gesehen wurden.
    pub seen: Vec<i64>,
    pub present: usize,
    /// Zeilen, die von Hand gelöscht oder entfernt wurden. Sie bleiben weg.
    pub removed: usize,
}

/// Was der Nutzer einzeln gelöscht hat, jeweils mit dem Tag des Löschens.
struct Gone {
    keys: HashSet<String>,
    seen: HashMap<i64, String>,
    listed: HashMap<i64, String>,
}

impl Gone {
    async fn load(db: &mut SqliteConnection, user_id: i64) -> AppResult<Self> {
        let viewings: Vec<(i64, String, String)> =
            sqlx::query_as("SELECT title_id, import_key, substr(deleted_at, 1, 10) FROM viewings WHERE user_id = ? AND deleted_at IS NOT NULL AND import_key IS NOT NULL ORDER BY deleted_at").bind(user_id).fetch_all(&mut *db).await?;
        let listed: Vec<(i64, String)> = sqlx::query_as("SELECT title_id, substr(deleted_at, 1, 10) FROM watchlist WHERE user_id = ? AND deleted_at IS NOT NULL").bind(user_id).fetch_all(db).await?;
        Ok(Self {
            keys: viewings.iter().map(|(_, key, _)| key.clone()).collect(),
            seen: viewings.into_iter().map(|(title_id, _, day)| (title_id, day)).collect(),
            listed: listed.into_iter().collect(),
        })
    }

    /// live: Es gibt noch andere Sichtungen. Dann zählt nur genau die gelöschte, sonst alles bis zum Tag des Löschens.
    fn has(&self, title_id: i64, row: &Row, live: bool) -> bool {
        let until = |days: &HashMap<i64, String>| days.get(&title_id).is_some_and(|day| row.date <= *day);
        match row.what {
            What::Watchlist => !live && until(&self.listed),
            What::Viewing if self.keys.contains(&row.key) => true,
            _ => !live && until(&self.seen),
        }
    }
}

pub async fn plan(db: &mut SqliteConnection, user_id: i64, rows: &[(i64, &Row)]) -> AppResult<Plan> {
    let rules = Rules::load(&mut *db, user_id).await?;
    let mut plan = Plan::default();
    let total = rows.len();
    let rows: Vec<(i64, &Row)> = rows.iter().filter_map(|&(title_id, row)| Some((rules.apply(title_id, &row.date)?, row))).collect();
    let existing: Vec<Existing> = sqlx::query_as("SELECT id, title_id, watched_on, seen_by, rating, note, source, import_key FROM viewings WHERE user_id = ? AND deleted_at IS NULL")
        .bind(user_id)
        .fetch_all(&mut *db)
        .await?;
    let listed: Vec<(i64, String, bool)> = sqlx::query_as("SELECT w.title_id, substr(w.created_at, 1, 10), w.started_at IS NOT NULL AND t.kind = 'serie' FROM watchlist w JOIN titles t ON t.id = w.title_id WHERE w.user_id = ? AND w.deleted_at IS NULL").bind(user_id).fetch_all(&mut *db).await?;

    let gone = Gone::load(&mut *db, user_id).await?;
    let live: HashSet<i64> = existing.iter().map(|e| e.title_id).collect();
    let rows: Vec<(i64, &Row)> = rows.into_iter().filter(|(title_id, row)| !gone.has(*title_id, row, live.contains(title_id))).collect();
    plan.removed = total - rows.len();

    let mut by_title: HashMap<i64, Vec<Existing>> = HashMap::new();
    for e in existing {
        by_title.entry(e.title_id).or_default().push(e);
    }
    let mut groups: BTreeMap<i64, Vec<&Row>> = BTreeMap::new();
    for (title_id, row) in rows.iter().filter(|(_, r)| r.what != What::Watchlist) {
        groups.entry(*title_id).or_default().push(row);
    }
    for (&title_id, rows) in &groups {
        let have = by_title.get(&title_id).map_or(&[][..], Vec::as_slice);
        let (from_imdb, from_letterboxd): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|r| r.source == Source::Imdb);
        if from_letterboxd.is_empty() {
            imdb(&mut plan, title_id, &from_imdb, have);
        } else if let (true, Some(row)) = (have.is_empty(), from_imdb.first()) {
            // Beide Dateien auf einmal wirken wie erst IMDb, dann Letterboxd.
            let first = Existing { id: 0, title_id, watched_on: row.date.clone(), seen_by: row.date.clone(), rating: row.rating, note: None, source: Some("imdb".into()), import_key: None };
            letterboxd(&mut plan, title_id, &from_letterboxd, &[first]);
            plan.remove.retain(|&id| id != 0);
        } else {
            plan.present += from_imdb.len();
            letterboxd(&mut plan, title_id, &from_letterboxd, have);
        }
    }
    // Eine angefangene Serie läuft weiter, ein angefangener Film ist danach gesehen.
    for (title_id, since, running) in &listed {
        if !running && plan.insert.iter().any(|i| i.title_id == *title_id && i.date >= *since) {
            plan.seen.push(*title_id);
        }
    }
    let mut listed: HashSet<i64> = listed.into_iter().map(|(title_id, ..)| title_id).collect();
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
        plan.insert.push(Insert { title_id, date: row.date.clone(), rating: row.rating, note: None, source: "imdb", key: row.key.clone() });
    }
}

fn letterboxd(plan: &mut Plan, title_id: i64, rows: &[&Row], have: &[Existing]) {
    let viewings: Vec<&&Row> = rows.iter().filter(|r| r.what == What::Viewing).collect();
    let by_viewing = !viewings.is_empty();
    let (old, kept): (Vec<&Existing>, Vec<&Existing>) = have.iter().partition(|e| e.replaceable(by_viewing));
    let from = plan.insert.len();

    if by_viewing {
        let mut keys = HashSet::new();
        // Ein Eintrag ohne genauen Tag steht nur für eine Sichtung aus der Datei.
        let mut used = HashSet::new();
        for row in viewings {
            let same_day = || kept.iter().copied().find(|e| e.watched_on == row.date && e.seen_by == row.date);
            let same = have.iter().find(|e| e.import_key.as_deref() == Some(&row.key)).or_else(same_day).or_else(|| kept.iter().copied().find(|e| e.covers(&row.date) && used.insert(e.id)));
            if let Some(entry) = same {
                plan.fill(entry, row.rating, row.note.as_ref());
            } else if !keys.insert(&row.key) {
                plan.present += 1;
            } else {
                plan.insert.push(Insert { title_id, date: row.date.clone(), rating: row.rating, note: row.note.clone(), source: "letterboxd", key: row.key.clone() });
            }
        }
        // Zwei Namen für denselben Film: Die Bewertung ohne Tag bringt nichts Neues.
        plan.present += rows.iter().filter(|r| r.what == What::Marked).count();
    } else if let Some(row) = rows.first() {
        plan.present += rows.len() - 1;
        let latest = kept.iter().filter(|e| e.from_letterboxd()).max_by(|a, b| a.watched_on.cmp(&b.watched_on));
        if let Some(last) = latest {
            let rating = row.rating.filter(|_| kept.iter().all(|e| e.rating.is_none()));
            let note = row.note.as_ref().filter(|_| kept.iter().all(|e| e.note != row.note));
            plan.fill(last, rating, note);
        } else if !kept.is_empty() {
            plan.present += 1;
        } else {
            // Ein echtes Sehdatum fehlt auf beiden Seiten. Das frühere liegt näher daran.
            let date = old.iter().map(|e| &e.watched_on).chain([&row.date]).min().unwrap_or(&row.date).clone();
            plan.insert.push(Insert { title_id, date, rating: row.rating, note: row.note.clone(), source: "letterboxd-film", key: row.key.clone() });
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
    let note = old.iter().find_map(|e| e.note.clone());
    if note.is_some() && new.iter().all(|i| i.note.is_none()) {
        if let Some(last) = new.iter_mut().max_by(|a, b| a.date.cmp(&b.date)) {
            last.note = note;
        }
    }
    let after = new.iter().filter(|i| i.rating.is_some()).max_by(|a, b| a.date.cmp(&b.date)).and_then(|i| i.rating);
    plan.replaced.push(Replaced { title_id, before, after });
    plan.remove.extend(old.iter().map(|e| e.id));
}

impl Plan {
    /// Trägt nach, was fehlt. Ein von Hand geänderter Eintrag bleibt, wie er ist.
    fn fill(&mut self, entry: &Existing, rating: Option<i64>, note: Option<&String>) {
        let rating = rating.filter(|_| entry.rating.is_none());
        let note = note.filter(|_| entry.note.is_none()).cloned();
        if entry.from_letterboxd() && (rating.is_some() || note.is_some()) {
            self.fill.push(Fill { id: entry.id, rating, note });
        } else {
            self.present += 1;
        }
    }

    pub fn notes(&self) -> usize {
        self.insert.iter().filter(|i| i.note.is_some()).count() + self.fill.iter().filter(|f| f.note.is_some()).count()
    }

    pub async fn apply(&self, db: &mut SqliteConnection, user_id: i64) -> AppResult<()> {
        for id in &self.remove {
            sqlx::query("UPDATE viewings SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ? AND user_id = ?")
                .bind(id)
                .bind(user_id)
                .execute(&mut *db)
                .await?;
        }
        for fill in &self.fill {
            sqlx::query("UPDATE viewings SET rating = COALESCE(rating, ?), note = COALESCE(note, ?) WHERE id = ? AND user_id = ?")
                .bind(fill.rating)
                .bind(&fill.note)
                .bind(fill.id)
                .bind(user_id)
                .execute(&mut *db)
                .await?;
        }
        for title_id in &self.seen {
            sqlx::query("UPDATE watchlist SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE user_id = ? AND title_id = ? AND deleted_at IS NULL")
                .bind(user_id)
                .bind(title_id)
                .execute(&mut *db)
                .await?;
        }
        for new in &self.insert {
            // Gleiche Kennung gibt es hier nur bei Einträgen, die ein früherer Import ersetzt hat.
            sqlx::query(
                "INSERT INTO viewings (user_id, title_id, watched_on, rating, note, source, import_key) VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (user_id, import_key) WHERE import_key IS NOT NULL DO UPDATE SET deleted_at = NULL, title_id = excluded.title_id,
                    watched_on = excluded.watched_on, vague = NULL, before_year = NULL, rating = excluded.rating, note = excluded.note, source = excluded.source",
            )
            .bind(user_id)
            .bind(new.title_id)
            .bind(&new.date)
            .bind(new.rating)
            .bind(&new.note)
            .bind(new.source)
            .bind(&new.key)
            .execute(&mut *db)
            .await?;
        }
        for (title_id, date) in &self.watchlist {
            sqlx::query(
                "INSERT INTO watchlist (user_id, title_id, created_at) VALUES (?, ?, ? || 'T12:00:00Z')
                 ON CONFLICT (user_id, title_id) DO UPDATE SET deleted_at = NULL, created_at = excluded.created_at, started_at = NULL, state = NULL,
                    at_season = NULL, at_episode = NULL, at_minute = NULL",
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
