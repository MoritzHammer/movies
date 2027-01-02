//! Regale teilen: Gesehenes, Lieblinge, Watchlist, Top 10, ein Genre oder eine Person als öffentliche Seite mit Filmrücken.
//!
//! Links und Seite macht das Kit (`Shares`). Hier steht, was sich teilen lässt (`what`, z. B. `jahr/2026`) und was darin
//! steht. Nach außen gehen Titel, Regie, Minuten, Sterne und Plakat, bei einem Jahr auch die Minuten je Monat, nie eine
//! Notiz oder ein genaues Datum.

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::{extract::State, routing::get, Json, Router};
use bauhaus_kit::{AppError, AppResult, CurrentUser, Look, Review, Shares, Shelf, ShelfItem};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::{
    poster_tones,
    tmdb::{Kind, IMAGE_HOST},
    Movies,
};

/// Ab so vielen Titeln steht ein Genre oder eine Person zur Auswahl.
const MIN: usize = 3;
/// Mehr Namen wären keine Auswahl mehr.
const MAX_NAMES: usize = 30;

pub fn shares(app: &Movies) -> Shares {
    let app = app.clone();
    Shares::new(app.kit.clone(), move |_, user, what| {
        let app = app.clone();
        async move { shelf(&app, user, &what).await }
    })
}

pub fn routes(app: Movies) -> Router {
    Router::new().route("/shares/auswahl", get(choices)).with_state(app)
}

#[derive(Serialize)]
struct Group {
    label: &'static str,
    items: Vec<Choice>,
}

#[derive(Serialize)]
struct Choice {
    what: String,
    label: String,
    count: usize,
}

/// Ein Rücken: ein Film, eine ganze Serie oder eine Staffel.
#[derive(Clone, sqlx::FromRow)]
struct Work {
    title_id: i64,
    kind: Kind,
    title: String,
    year: Option<i64>,
    poster: Option<String>,
    runtime: Option<i64>,
    episodes: Option<i64>,
    season: Option<i64>,
    genres: Option<String>,
    rating: Option<i64>,
    /// Woraus die Liste besteht: bei Gesehenem das Jahr, bei Top 10 und Watchlist fürs Jahr deren Jahr.
    in_year: Option<i64>,
    /// Nur bei Gesehenem.
    in_month: Option<i64>,
    /// Nur auf der Watchlist: gerade angefangen.
    started: bool,
}

#[derive(sqlx::FromRow)]
struct Credit {
    title_id: i64,
    person_id: i64,
    name: String,
    role: String,
}

struct Collection {
    /// Jede Sichtung, neueste zuerst.
    seen: Vec<Work>,
    favorites: Vec<Work>,
    watchlist: Vec<Work>,
    plans: Vec<Work>,
    top: Vec<Work>,
    credits: Vec<Credit>,
}

/// Sterne eines Titels, der nicht als Sichtung in der Liste steht: die neuesten für den Film oder die ganze Serie.
const LATEST: &str = "(SELECT v.rating FROM viewings v WHERE v.title_id = t.id AND v.user_id = ?1 AND v.deleted_at IS NULL AND v.season IS NULL AND v.rating IS NOT NULL
    ORDER BY v.watched_on DESC, v.id DESC LIMIT 1)";

/// `from` nennt die eigene Tabelle als `x` mit `title_id` und `user_id`, samt Bedingung und Reihenfolge.
async fn works(db: &SqlitePool, user: i64, rating: &str, in_year: &str, started: &str, from: (&str, &str)) -> AppResult<Vec<Work>> {
    let query = format!(
        "SELECT t.id AS title_id, t.kind, t.title, t.year, COALESCE(p.path, t.poster) AS poster, t.runtime,
            (SELECT SUM(s.episodes) FROM title_seasons s WHERE s.title_id = t.id AND s.air_date <= date('now')) AS episodes,
            NULL AS season, t.genres, {rating} AS rating, {in_year} AS in_year, NULL AS in_month, {started} AS started
         FROM {} x JOIN titles t ON t.id = x.title_id LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = x.user_id
         WHERE x.user_id = ?1 AND {}",
        from.0, from.1
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(query)).bind(user).fetch_all(db).await?)
}

impl Collection {
    async fn load(db: &SqlitePool, user: i64) -> AppResult<Self> {
        let seen = sqlx::query_as(
            "SELECT t.id AS title_id, t.kind, t.title, t.year, COALESCE(p.path, t.poster) AS poster, t.runtime,
                (SELECT SUM(s.episodes) FROM title_seasons s WHERE s.title_id = t.id AND (s.season = v.season OR (v.season IS NULL AND s.air_date <= v.seen_by))) AS episodes,
                v.season, t.genres, v.rating, CASE WHEN v.watched GLOB '[0-9]*' THEN CAST(substr(v.watched, 1, 4) AS INTEGER) END AS in_year, CASE WHEN v.vague IS NULL THEN CAST(substr(v.watched_on, 6, 2) AS INTEGER) END AS in_month, 0 AS started
             FROM viewings v JOIN titles t ON t.id = v.title_id LEFT JOIN poster_choices p ON p.title_id = t.id AND p.user_id = v.user_id
             WHERE v.user_id = ? AND v.deleted_at IS NULL ORDER BY v.watched_on DESC, v.id DESC",
        )
        .bind(user)
        .fetch_all(db)
        .await?;
        let credits = sqlx::query_as(
            "SELECT c.title_id, c.person_id, p.name, c.role FROM title_people c JOIN people p ON p.id = c.person_id
             WHERE c.title_id IN (SELECT title_id FROM viewings WHERE user_id = ?1 UNION SELECT title_id FROM watchlist WHERE user_id = ?1
                UNION SELECT title_id FROM favorites WHERE user_id = ?1 UNION SELECT title_id FROM year_list WHERE user_id = ?1)
             ORDER BY c.title_id, c.position",
        )
        .bind(user)
        .fetch_all(db)
        .await?;
        let still_seen = "EXISTS (SELECT 1 FROM viewings v WHERE v.user_id = ?1 AND v.title_id = x.title_id AND v.deleted_at IS NULL AND CAST(substr(v.watched_on, 1, 4) AS INTEGER) = x.year)";
        Ok(Self {
            seen,
            credits,
            favorites: works(db, user, LATEST, "NULL", "0", ("favorites", "1 ORDER BY x.position")).await?,
            watchlist: works(db, user, "NULL", "NULL", "x.started_at IS NOT NULL", ("watchlist", "x.deleted_at IS NULL AND x.state IS NULL ORDER BY COALESCE(x.priority, 0) DESC, x.created_at DESC, x.id DESC")).await?,
            plans: works(db, user, "NULL", "x.year", "0", ("year_list", "x.deleted_at IS NULL ORDER BY x.added_at, x.id")).await?,
            top: works(db, user, LATEST, "x.year", "0", ("top_ten", &format!("{still_seen} ORDER BY x.position"))).await?,
        })
    }

    /// Gesehenes, jeder Film und jede Staffel einmal mit den neuesten Sternen.
    fn seen(&self, keep: impl Fn(&Work) -> bool) -> Vec<&Work> {
        let mut known = HashSet::new();
        self.seen.iter().filter(|w| keep(w)).filter(|w| known.insert((w.title_id, w.season))).collect()
    }

    /// Titel, Zusatz rechts und der Inhalt in der Reihenfolge des Regals.
    fn pick(&self, what: &str) -> AppResult<(String, Option<String>, Vec<&Work>)> {
        let parts: Vec<&str> = what.splitn(2, '/').collect();
        let plain = |title: &str, works| Ok((title.to_string(), None, works));
        match parts[..] {
            ["gesehen"] => plain("Alles Gesehene", self.seen(|_| true)),
            ["bestes"] => plain("Fünf Sterne", self.seen(|_| true).into_iter().filter(|w| w.rating == Some(10)).collect()),
            ["watchlist"] => plain("Watchlist", self.watchlist.iter().filter(|w| !w.started).collect()),
            ["gerade"] => plain("Schaue ich gerade", self.watchlist.iter().filter(|w| w.started).collect()),
            ["lieblinge", kind] => {
                let kind = kind_of(kind)?;
                plain(if kind == Kind::Film { "Lieblingsfilme" } else { "Lieblingsserien" }, self.favorites.iter().filter(|w| w.kind == kind).collect())
            }
            [list @ ("jahr" | "filme" | "serien"), year] => {
                let year = year_of(year)?;
                let (title, kind) = match list {
                    "filme" => ("Filme", Some(Kind::Film)),
                    "serien" => ("Serien", Some(Kind::Serie)),
                    _ => ("Gesehen", None),
                };
                let mut works = self.seen(|w| w.in_year == Some(year) && kind.is_none_or(|k| w.kind == k));
                works.reverse();
                Ok((title.into(), Some(year.to_string()), works))
            }
            ["plan", year] => {
                let year = year_of(year)?;
                Ok(("Watchlist".into(), Some(year.to_string()), self.plans.iter().filter(|w| w.in_year == Some(year)).collect()))
            }
            ["top", rest] => {
                let (year, kind) = rest.split_once('/').ok_or(AppError::NotFound)?;
                let (year, kind) = (year_of(year)?, kind_of(kind)?);
                let title = if kind == Kind::Film { "Top 10 Filme" } else { "Top 10 Serien" };
                Ok((title.into(), Some(year.to_string()), self.top.iter().filter(|w| w.in_year == Some(year) && w.kind == kind).collect()))
            }
            ["genre", name] if !name.is_empty() => plain(name, self.seen(|w| genres(w).any(|g| g == name))),
            [role @ ("regie" | "mit"), id] => {
                let id: i64 = id.parse().map_err(|_| AppError::NotFound)?;
                let found: Vec<&Credit> = self.credits.iter().filter(|c| c.person_id == id && c.role == role_of(role)).collect();
                let name = found.first().ok_or(AppError::NotFound)?.name.as_str();
                let titles: HashSet<i64> = found.iter().map(|c| c.title_id).collect();
                plain(&if role == "mit" { format!("Mit {name}") } else { format!("Von {name}") }, self.seen(|w| titles.contains(&w.title_id)))
            }
            _ => Err(AppError::NotFound),
        }
    }

    fn choices(&self, shared: &[String]) -> Vec<Group> {
        let choice = |what: String, min: usize| {
            let (title, mark, works) = self.pick(&what).ok()?;
            let keep = works.len() >= min || shared.contains(&what);
            keep.then(|| Choice { label: [Some(title), mark].into_iter().flatten().collect::<Vec<_>>().join(" "), count: works.len(), what })
        };
        let some = |list: Vec<String>, min: usize| list.into_iter().filter_map(|what| choice(what, min)).collect::<Vec<_>>();
        // Was schon geteilt ist, bleibt wählbar, auch wenn gerade nichts mehr darin steht.
        let with = |kinds: &[&str], found: Vec<String>| {
            let mut known = HashSet::new();
            let old = shared.iter().filter(|w| kinds.contains(&w.split('/').next().unwrap_or_default())).cloned();
            found.into_iter().chain(old).filter(|w| known.insert(w.clone())).collect::<Vec<_>>()
        };
        let years = |works: &[Work]| {
            let mut all: Vec<i64> = works.iter().filter_map(|w| w.in_year).collect();
            all.sort_unstable_by(|a, b| b.cmp(a));
            all.dedup();
            all
        };
        let seen = years(&self.seen);
        // Nur getrennt anbieten, was im Jahr gemischt ist. Sonst wäre es zweimal dasselbe.
        let mixed = |year: &&i64| [Kind::Film, Kind::Serie].iter().all(|k| self.seen.iter().any(|w| w.in_year == Some(**year) && w.kind == *k));
        let lists = ["gesehen", "bestes", "lieblinge/film", "lieblinge/serie", "gerade", "watchlist"].map(String::from).into_iter();
        let plans = years(&self.plans).into_iter().map(|y| format!("plan/{y}"));
        let both = |f: &dyn Fn(&str) -> String| [f("film"), f("serie")];

        let mut genre_count: BTreeMap<&str, usize> = BTreeMap::new();
        let mut people: HashMap<(&str, i64), HashSet<i64>> = HashMap::new();
        let titles = self.seen(|_| true);
        titles.iter().flat_map(|w| genres(w)).for_each(|g| *genre_count.entry(g).or_default() += 1);
        let seen_ids: HashSet<i64> = titles.iter().map(|w| w.title_id).collect();
        for c in self.credits.iter().filter(|c| seen_ids.contains(&c.title_id)) {
            people.entry((c.role.as_str(), c.person_id)).or_default().insert(c.title_id);
        }
        let most = |role: &str| {
            let mut ids: Vec<(usize, i64)> = people.iter().filter(|((r, _), t)| *r == role_of(role) && t.len() >= MIN).map(|((_, id), t)| (t.len(), *id)).collect();
            ids.sort_unstable_by_key(|(n, id)| (std::cmp::Reverse(*n), *id));
            ids.into_iter().take(MAX_NAMES).map(|(_, id)| format!("{role}/{id}")).collect::<Vec<_>>()
        };
        let mut by_genre: Vec<(&str, usize)> = genre_count.into_iter().collect();
        by_genre.sort_by_key(|(_, n)| std::cmp::Reverse(*n));

        vec![
            Group { label: "Jahre", items: some(with(&["jahr"], seen.iter().map(|y| format!("jahr/{y}")).collect()), 1) },
            Group { label: "Listen", items: some(with(&["plan"], lists.chain(plans).collect()), 1) },
            Group { label: "Top 10", items: some(with(&["top"], years(&self.top).into_iter().flat_map(|y| both(&|k| format!("top/{y}/{k}"))).collect()), 1) },
            Group { label: "Nur Filme oder Serien", items: some(with(&["filme", "serien"], seen.iter().filter(mixed).flat_map(|y| [format!("filme/{y}"), format!("serien/{y}")]).collect()), 1) },
            Group { label: "Genres", items: some(with(&["genre"], by_genre.into_iter().map(|(g, _)| format!("genre/{g}")).collect()), MIN) },
            Group { label: "Regie", items: some(with(&["regie"], most("regie")), 1) },
            Group { label: "Besetzung", items: some(with(&["mit"], most("mit")), 1) },
        ]
    }

    /// Minuten je Monat und Platz 1 der Top 10. Jeder Film und jede Staffel zählt einmal, wie im Regal.
    fn review(&self, what: &str, works: &[&Work]) -> Option<Review> {
        let (_, year) = what.split_once('/').filter(|(list, _)| ["jahr", "filme", "serien"].contains(list))?;
        let year: i64 = year.parse().ok()?;
        let mut review = Review::default();
        for work in works {
            if let Some(sum) = work.in_month.and_then(|m| review.months.get_mut(usize::try_from(m - 1).ok()?)) {
                *sum += minutes(work).unwrap_or(0);
            }
        }
        // Platz 1 bei den Filmen, sonst der bei den Serien. Die Liste ist nach Platz geordnet.
        let best = |kind: Kind| self.top.iter().find(|w| w.in_year == Some(year) && w.kind == kind);
        let first = [Kind::Film, Kind::Serie].into_iter().filter_map(best).find_map(|t| works.iter().position(|w| w.title_id == t.title_id));
        review.favorite = first.map(|n| n.to_string());
        Some(review)
    }

    fn item(&self, n: usize, work: &Work, tones: &HashMap<String, &'static str>) -> ShelfItem {
        let film = work.kind == Kind::Film;
        // Bei Serien steht an dieser Stelle, von wem sie stammt.
        let role = if film { "regie" } else { "idee" };
        let by: Vec<&str> = self.credits.iter().filter(|c| c.title_id == work.title_id && c.role == role).map(|c| c.name.as_str()).collect();
        let note: Vec<String> = [(!film).then(|| work.season.map_or_else(|| "Serie".to_string(), |s| format!("Staffel {s}"))), work.year.map(|y| y.to_string())].into_iter().flatten().collect();
        ShelfItem {
            id: n.to_string(),
            title: work.season.map_or_else(|| work.title.clone(), |s| format!("{} S{s}", work.title)),
            by: Some(by.join(", ")).filter(|b| !b.is_empty()),
            size: minutes(work),
            rating: work.rating,
            cover: work.poster.as_ref().map(|path| format!("{IMAGE_HOST}/t/p/w342{path}")),
            note: Some(note.join(", ")).filter(|n| !n.is_empty()),
            month: None,
            tone: work.poster.as_ref().and_then(|path| tones.get(path).copied()),
            imprint: (!film).then_some("Serie"),
        }
    }
}

/// Laufzeit des Films oder aller Folgen.
fn minutes(work: &Work) -> Option<i64> {
    if work.kind == Kind::Film { work.runtime } else { work.runtime.zip(work.episodes).map(|(minutes, episodes)| minutes * episodes) }
}

fn genres(work: &Work) -> impl Iterator<Item = &str> {
    work.genres.as_deref().unwrap_or_default().split(',').map(str::trim).filter(|g| !g.is_empty())
}

fn role_of(what: &str) -> &str {
    if what == "mit" { "besetzung" } else { what }
}

fn kind_of(raw: &str) -> AppResult<Kind> {
    match raw {
        "film" => Ok(Kind::Film),
        "serie" => Ok(Kind::Serie),
        _ => Err(AppError::NotFound),
    }
}

fn year_of(raw: &str) -> AppResult<i64> {
    raw.parse().ok().filter(|y| raw.len() == 4 && (1000..=9999).contains(y)).ok_or(AppError::NotFound)
}

async fn shelf(app: &Movies, user: i64, what: &str) -> AppResult<Shelf> {
    let db = &app.kit.db;
    let owner = sqlx::query_scalar("SELECT COALESCE(NULLIF(TRIM(display_name), ''), username) FROM users WHERE id = ?").bind(user).fetch_one(db).await?;
    let collection = Collection::load(db, user).await?;
    let (title, mark, works) = collection.pick(what)?;
    let nouns = if works.iter().all(|w| w.kind == Kind::Film) { ["Film", "Filme"] } else { ["Titel", "Titel"] };
    let tones = poster_tones::of(app, works.iter().filter_map(|w| w.poster.clone()).collect()).await.unwrap_or_else(|err| {
        tracing::warn!(error = ?err, "poster tones failed");
        HashMap::new()
    });
    let order = match what.split('/').next().unwrap_or_default() {
        "lieblinge" | "top" => Some("Platz"),
        "watchlist" | "gerade" => Some("Priorität"),
        "plan" => None,
        _ => Some("Datum gesehen"),
    };
    let review = collection.review(what, &works);
    // Den Monat verrät nur ein einzelnes Jahr.
    let items = works.iter().enumerate().map(|(n, work)| ShelfItem { month: review.as_ref().and(work.in_month).and_then(|m| u32::try_from(m).ok()), ..collection.item(n, work, &tones) }).collect();
    Ok(Shelf { owner: Some(owner), title, mark, unit: "Minuten", look: Look::Dvd, nouns, order, review, items })
}

async fn choices(State(app): State<Movies>, user: CurrentUser) -> AppResult<Json<Vec<Group>>> {
    let db = &app.kit.db;
    let shared: Vec<String> = sqlx::query_scalar("SELECT what FROM kit_shares WHERE user_id = ?").bind(user.id).fetch_all(db).await?;
    Ok(Json(Collection::load(db, user.id).await?.choices(&shared)))
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use bauhaus_kit::testing::{call, call_ext};
    use serde_json::{json, Value};

    use crate::testing::app;

    async fn log(app: &Router, user: &str, entry: Value) {
        let (status, answer) = call(app, user, "POST", "/api/diary", Some(entry)).await;
        assert_eq!(status, 201, "{answer}");
    }

    async fn preview(app: &Router, user: &str, what: &str) -> (u16, Value) {
        call(app, user, "GET", &format!("/api/shares/vorschau?what={what}"), None).await
    }

    async fn titles(app: &Router, user: &str, what: &str) -> Vec<String> {
        let (status, shelf) = preview(app, user, what).await;
        assert_eq!(status, 200, "{what}: {shelf}");
        shelf["items"].as_array().unwrap().iter().map(|i| i["title"].as_str().unwrap().to_string()).collect()
    }

    /// 2026: erst Staffel 1, dann zweimal „Heat“. 2025: noch einmal „Heat“.
    async fn fill(app: &Router) {
        let heat = |day: &str, rating: i64| json!({ "kind": "film", "tmdb_id": 949, "watched_on": day, "rating": rating, "note": "streng geheim" });
        log(app, "alice", json!({ "kind": "serie", "tmdb_id": 1396, "season": 1, "watched_on": "2026-01-02" })).await;
        log(app, "alice", heat("2026-02-01", 4)).await;
        log(app, "alice", heat("2026-03-01", 10)).await;
        log(app, "alice", heat("2025-03-01", 7)).await;
    }

    #[tokio::test]
    async fn jede_auswahl_zeigt_das_richtige() {
        let (_, app) = app("regale").await;
        fill(&app).await;
        for (path, body) in [("favorites/film", json!({ "tmdb_ids": [949] })), ("top-ten/2026/film", json!({ "tmdb_ids": [949] })), ("year-list/2027/film/950", json!({}))] {
            assert!(call(&app, "alice", "PUT", &format!("/api/{path}"), Some(body)).await.0 < 300, "{path}");
        }
        let series = "Breaking Bad S1";
        for (what, want) in [
            ("jahr/2026", &[series, "Heat"][..]), ("jahr/2025", &["Heat"]), ("jahr/1999", &[]), ("filme/2026", &["Heat"]), ("serien/2026", &[series]),
            ("gesehen", &["Heat", series]), ("bestes", &["Heat"]), ("lieblinge/film", &["Heat"]), ("lieblinge/serie", &[]), ("top/2026/film", &["Heat"]), ("top/2025/film", &[]),
            ("watchlist", &["Bald"]), ("plan/2027", &["Bald"]), ("gerade", &[]), ("genre/Krimi", &["Heat", series]), ("genre/Drama", &[series]), ("regie/638", &["Heat"]), ("mit/1158", &["Heat"]),
        ] {
            assert_eq!(titles(&app, "alice", what).await, want, "{what}");
        }
        for what in ["", "quatsch", "jahr", "jahr/", "jahr/26", "jahr/%2B026", "top/2026", "top/2026/buch", "lieblinge/x", "regie/x", "regie/5", "genre/", "notiz/1"] {
            assert_eq!(preview(&app, "alice", what).await.0, 404, "{what}");
        }

        let (_, shelf) = preview(&app, "alice", "jahr/2026").await;
        assert_eq!((&shelf["title"], &shelf["mark"], &shelf["owner"], &shelf["nouns"][1]), (&json!("Gesehen"), &json!("2026"), &json!("alice"), &json!("Titel")));
        // Drei Folgen zu 47 Minuten.
        assert_eq!(shelf["items"][0], json!({ "id": "0", "imprint": "Serie", "title": series, "by": "Vince Gilligan", "size": 141, "month": 1, "tone": "blue", "rating": null, "cover": "https://image.tmdb.org/t/p/w342/bb.jpg", "note": "Staffel 1, 2008" }));
        assert_eq!(shelf["items"][1], json!({ "id": "1", "imprint": null, "title": "Heat", "by": "Michael Mann", "size": 170, "month": 3, "tone": "blue", "rating": 10, "cover": "https://image.tmdb.org/t/p/w342/heat.jpg", "note": "1995" }));
    }

    #[tokio::test]
    async fn auswahl_nennt_nur_was_es_gibt() {
        let (_, app) = app("regale_auswahl").await;
        fill(&app).await;
        let list = async |user: &str| -> Vec<(String, String, i64)> {
            let (_, groups) = call(&app, user, "GET", "/api/shares/auswahl", None).await;
            groups.as_array().unwrap().iter().flat_map(|g| g["items"].as_array().unwrap().clone()).map(|c| (c["what"].as_str().unwrap().into(), c["label"].as_str().unwrap().into(), c["count"].as_i64().unwrap())).collect()
        };
        let row = |what: &str, label: &str, count: i64| (what.to_string(), label.to_string(), count);
        let first = [row("jahr/2026", "Gesehen 2026", 2), row("jahr/2025", "Gesehen 2025", 1), row("gesehen", "Alles Gesehene", 2), row("bestes", "Fünf Sterne", 1), row("filme/2026", "Filme 2026", 1), row("serien/2026", "Serien 2026", 1)];
        assert_eq!(list("alice").await, first);
        assert!(list("bob").await.is_empty());

        // Geteiltes bleibt stehen, auch unter der Mindestzahl.
        for what in ["regie/638", "genre/Krimi", "watchlist"] {
            assert_eq!(call(&app, "alice", "POST", "/api/shares", Some(json!({ "what": what }))).await.0, 200);
        }
        let now = list("alice").await;
        assert!(now.contains(&row("regie/638", "Von Michael Mann", 1)) && now.contains(&row("genre/Krimi", "Krimi", 2)) && now.contains(&row("watchlist", "Watchlist", 0)), "{now:?}");
    }

    /// Pflichttest für jeden Bereich: Ein zweiter Nutzer sieht nichts und kann den Link nicht zurückziehen.
    #[tokio::test]
    async fn link_zeigt_nur_das_regal_seines_besitzers() {
        let (_, app) = app("regale_link").await;
        fill(&app).await;
        log(&app, "bob", json!({ "kind": "serie", "tmdb_id": 1396, "watched_on": "2026-04-01", "note": "Bobs Notiz" })).await;
        let (_, link) = call(&app, "alice", "POST", "/api/shares", Some(json!({ "what": "jahr/2026" }))).await;
        let (page, id) = (link["path"].as_str().unwrap().to_string(), &link["id"]);
        let data = async || call_ext(&app, None, "GET", &format!("{page}/daten"), None).await;

        let (status, shelf) = data().await;
        assert_eq!((status, shelf["items"].as_array().unwrap().len()), (200, 2));
        let text = shelf.to_string();
        assert!(!text.contains("geheim") && !text.contains("Bob") && !text.contains("2026-"), "{text}");
        assert_eq!(titles(&app, "bob", "jahr/2026").await, ["Breaking Bad"]);
        assert_eq!(call(&app, "bob", "GET", "/api/shares", None).await.1, json!([]));
        assert_eq!(call(&app, "bob", "DELETE", &format!("/api/shares/{id}"), None).await.0, 404);

        // Jahresrückblick: 141 Minuten im Januar, 170 im März (der Februar war derselbe Film). Ohne Top 10 kein Favorit.
        assert_eq!(shelf["review"], json!({ "months": [141, 0, 170, 0, 0, 0, 0, 0, 0, 0, 0, 0], "favorite": null }));
        assert_eq!(call(&app, "alice", "PUT", "/api/top-ten/2026/film", Some(json!({ "tmdb_ids": [949] }))).await.0, 204);
        let (_, shelf) = data().await;
        assert_eq!((&shelf["review"]["favorite"], &shelf["items"][1]["title"]), (&json!("1"), &json!("Heat")));
        assert_eq!(preview(&app, "alice", "gesehen").await.1["review"], Value::Null);

        // Gelöschtes verschwindet sofort.
        let (_, diary) = call(&app, "alice", "GET", "/api/diary", None).await;
        call(&app, "alice", "DELETE", &format!("/api/diary/{}", diary[2]["id"]), None).await;
        assert_eq!(data().await.1["items"].as_array().unwrap().len(), 1);
        assert_eq!(call(&app, "alice", "DELETE", &format!("/api/shares/{id}"), None).await.0, 204);
        assert_eq!(data().await.0, 404);
    }
}
