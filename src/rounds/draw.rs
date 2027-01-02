//! Sucht die Filme einer Runde aus. Vorn steht, was auf der Watchlist eines Mitwirkenden ist und zu den Genres passt, dann
//! einiges, wozu jemand früher Ja gesagt hat. Der Rest kommt von TMDB: bekannt, gut bewertet und bei den Diensten verfügbar.
//! Was jemand kürzlich abgelehnt oder, bei „Nur Ungesehenes“, schon gesehen hat, fehlt, ohne dass die anderen erfahren, warum.

use std::collections::{HashMap, HashSet};

use bauhaus_kit::{db::begin_write, AppError, AppResult};
use tokio::task::JoinSet;

use super::{members, services, Offer, Round};
use crate::{
    discover::{genre_names, random},
    omdb,
    tmdb::{Bar, Kind, Providers, Title},
    Movies,
};

/// Aus so vielen Seiten bei TMDB wird gezogen, damit nicht immer dieselben Filme kommen.
const PAGES: usize = 10;
/// Bei so vielen passenden Filmen von der Watchlist und so vielen mit einem früheren Ja wird nachgesehen, wo sie laufen.
const KNOWN: usize = 50;
/// So lange kommt ein Film nach einem Nein nicht wieder.
const NO_AGE: &str = "-90 days";
/// So lange rückt ein Film nach einem Ja nach vorn.
const YES_AGE: &str = "-5 months";
const PARALLEL: usize = 8;
/// Erst gut und bekannt, und wenn das nicht reicht, auch weniger bekannt.
const BARS: [Bar; 2] = [Bar { rating: "6.5", votes: "300" }, Bar { rating: "6", votes: "50" }];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Watchlist,
    /// Jemand hat früher Ja gesagt.
    Yes,
    Tmdb,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Candidate {
    pub tmdb_id: i64,
    pub genres: Vec<i64>,
    pub source: Source,
}

/// Wo ein Film laufen muss.
struct Where {
    services: Vec<i64>,
    buy: bool,
}

impl Where {
    /// Ohne gewählte Dienste gilt alles.
    fn anywhere(&self) -> bool {
        !self.buy && self.services.is_empty()
    }

    fn fits(&self, places: &Providers) -> bool {
        let streams = || places.subscription.iter().chain(&places.free);
        if self.buy { streams().chain(&places.buy).next().is_some() } else { streams().any(|o| self.services.contains(&o.provider.id)) }
    }
}

/// Zieht und speichert die Filme, oder bei „Bis zum Match“ weitere. Haben zwei gleichzeitig gezogen, gilt, wer zuerst fertig war.
pub(super) async fn draw(app: &Movies, round: &Round) -> AppResult<()> {
    let members = members(app, round).await?;
    let users: Vec<i64> = members.iter().filter(|m| m.seat.is_some()).filter_map(|m| m.user_id).collect();
    let wishes: Vec<Vec<i64>> = members.iter().filter_map(|m| m.wishes().transpose()).collect::<AppResult<_>>()?;
    let mut ids: Vec<i64> = services(app, round).await?.into_iter().filter(|(user, _)| users.contains(user)).map(|(_, id)| id).collect();
    ids.dedup();
    let place = Where { services: ids, buy: round.buy };

    let users = serde_json::to_string(&users)?;
    let shown: Vec<i64> = sqlx::query_scalar("SELECT tmdb_id FROM round_films WHERE round_id = ?").bind(round.id).fetch_all(&app.kit.db).await?;
    let next: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(position) + 1, 0) FROM round_films WHERE round_id = ?").bind(round.id).fetch_one(&app.kit.db).await?;
    let mut skip = unwanted(app, round, &users).await?;
    skip.extend(&shown);
    let size = round.size as usize;
    let mut pool = known(app, round, &users, &wishes, &place, &skip).await?;
    pool.extend(at_tmdb(app, round, &wishes, &place, skip, &pool, shown.len()).await?);
    let picked = pick(pool, &wishes, size);
    if picked.is_empty() {
        if round.drawn {
            return Ok(());
        }
        return Err(AppError::bad("Dazu finde ich bei euren Diensten gerade nichts. Nehmt noch ein Genre dazu."));
    }

    let (mut films, mut problem) = (vec![], None);
    for (nth, batch) in picked.chunks(PARALLEL).enumerate() {
        let mut tasks = JoinSet::new();
        for (i, film) in batch.iter().enumerate() {
            let (app, kind, tmdb_id, position) = (app.clone(), round.kind, film.tmdb_id, next + (nth * PARALLEL + i) as i64);
            tasks.spawn(async move { (position, details(&app, kind, tmdb_id).await) });
        }
        while let Some(done) = tasks.join_next().await {
            match done? {
                (position, Ok((title, imdb, offers))) => films.push((position, title, imdb, serde_json::to_string(&offers)?)),
                // Ein einzelner Film ohne Antwort hält die Runde nicht auf.
                (_, Err(AppError::NotFound)) => {}
                (_, Err(AppError::Upstream(text))) => problem = Some(text),
                (_, Err(err)) => return Err(err),
            }
        }
    }
    if let (true, Some(text)) = (films.is_empty(), problem) {
        return Err(AppError::Upstream(text));
    }

    let mut tx = begin_write(&app.kit.db).await?;
    let first = sqlx::query("UPDATE rounds SET drawn_at = COALESCE(drawn_at, strftime('%Y-%m-%dT%H:%M:%SZ', 'now')) WHERE id = ?1 AND (drawn_at IS NULL OR until_match) AND ended_at IS NULL AND (SELECT COUNT(*) FROM round_films WHERE round_id = ?1) = ?2")
        .bind(round.id)
        .bind(shown.len() as i64)
        .execute(&mut *tx).await?.rows_affected() == 1;
    if !first || films.is_empty() {
        // Ohne commit bleibt die Runde offen.
        return Ok(());
    }
    for (position, title, imdb, offers) in films {
        // Für die Liste der Entscheidungen, wenn es die Runde nicht mehr gibt.
        sqlx::query("INSERT OR REPLACE INTO list_titles (kind, tmdb_id, title, poster) VALUES (?, ?, ?, ?)").bind(round.kind).bind(title.tmdb_id).bind(&title.title).bind(&title.poster).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO round_films (round_id, tmdb_id, position, title, original_title, year, poster, overview, genres, runtime, tmdb_rating, tmdb_votes, imdb, offers) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(round.id)
            .bind(title.tmdb_id)
            .bind(position)
            .bind(title.title)
            .bind(title.original_title)
            .bind(title.year)
            .bind(title.poster)
            .bind(title.about.overview)
            .bind(title.about.genres)
            .bind(title.runtime)
            .bind(title.tmdb_rating)
            .bind(title.tmdb_votes)
            .bind(imdb)
            .bind(offers)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn details(app: &Movies, kind: Kind, tmdb_id: i64) -> AppResult<(Title, Option<f64>, Vec<Offer>)> {
    let (title, places) = tokio::try_join!(app.tmdb.title(kind, tmdb_id), app.tmdb.providers(kind, tmdb_id))?;
    let imdb = match &title.imdb_id {
        Some(id) => omdb::ratings_of(app, id).await?.0.imdb,
        None => None,
    };
    let streams = places.subscription.into_iter().chain(places.free).map(|o| (o, false));
    let offers = streams.chain(places.buy.into_iter().map(|o| (o, true))).map(|(o, buy)| Offer { id: o.provider.id, name: o.provider.name, buy }).collect();
    Ok((title, imdb, offers))
}

/// Was jemand vor Kurzem abgelehnt hat und bei „Nur Ungesehenes“ auch, was jemand gesehen hat. Allein zählen frühere Entscheidungen nicht, auch kein Ja.
async fn unwanted(app: &Movies, round: &Round, users: &str) -> AppResult<HashSet<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT t.tmdb_id FROM viewings v JOIN titles t ON t.id = v.title_id AND t.kind = ?3 WHERE ?5 AND v.deleted_at IS NULL AND v.user_id IN (SELECT value FROM json_each(?1))
         UNION SELECT tmdb_id FROM decisions WHERE NOT yes AND kind = ?3 AND NOT ?4 AND decided_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?2) AND user_id IN (SELECT value FROM json_each(?1))",
    )
    .bind(users)
    .bind(NO_AGE)
    .bind(round.kind)
    .bind(round.alone())
    .bind(round.unseen)
    .fetch_all(&app.kit.db)
    .await?;
    Ok(ids.into_iter().collect())
}

/// Vorgemerktes und früher Gewolltes, das erschienen und verfügbar ist und zu mindestens einem Wunsch passt. Was mehrere wollen, zuerst.
async fn known(app: &Movies, round: &Round, users: &str, wishes: &[Vec<i64>], place: &Where, skip: &HashSet<i64>) -> AppResult<Vec<Candidate>> {
    let listed: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT t.tmdb_id, t.genres FROM watchlist w JOIN titles t ON t.id = w.title_id AND t.kind = ?2 AND t.owner_id IS NULL
         WHERE w.deleted_at IS NULL AND w.started_at IS NULL AND w.user_id IN (SELECT value FROM json_each(?1)) AND t.year <= CAST(strftime('%Y', 'now') AS INTEGER)
         GROUP BY t.id ORDER BY COUNT(*) DESC, random()",
    )
    .bind(users)
    .bind(round.kind)
    .fetch_all(&app.kit.db)
    .await?;
    let wanted: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT tmdb_id, genres FROM decisions WHERE yes AND kind = ?3 AND NOT ?4 AND genres IS NOT NULL AND decided_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?2) AND user_id IN (SELECT value FROM json_each(?1))
         GROUP BY tmdb_id ORDER BY COUNT(*) DESC, random()",
    )
    .bind(users)
    .bind(YES_AGE)
    .bind(round.kind)
    .bind(round.alone())
    .fetch_all(&app.kit.db)
    .await?;
    let on_list: HashSet<i64> = listed.iter().map(|(id, _)| *id).collect();
    let fitting = |rows: Vec<(i64, Option<String>)>, source: Source| -> Vec<Candidate> {
        rows.into_iter()
            .filter(|(id, _)| !skip.contains(id) && (source == Source::Watchlist || !on_list.contains(id)))
            .map(|(tmdb_id, names)| Candidate { tmdb_id, genres: numbers(round.kind, names), source })
            .filter(|film| wishes.iter().any(|w| fits(film, w)))
            .take(KNOWN)
            .collect()
    };
    let films = [fitting(listed, Source::Watchlist), fitting(wanted, Source::Yes)].concat();
    let mut available: Vec<(usize, Candidate)> = vec![];
    for batch in films.into_iter().enumerate().collect::<Vec<_>>().chunks(PARALLEL) {
        if place.anywhere() {
            available.extend(batch.iter().cloned());
            continue;
        }
        let mut tasks = JoinSet::new();
        for (i, film) in batch.iter().cloned() {
            let (app, kind) = (app.clone(), round.kind);
            tasks.spawn(async move { (app.tmdb.providers(kind, film.tmdb_id).await, i, film) });
        }
        while let Some(done) = tasks.join_next().await {
            match done? {
                (Ok(places), i, film) if place.fits(&places) => available.push((i, film)),
                // Ohne Antwort fehlt nur dieser eine Film.
                (Ok(_) | Err(AppError::NotFound | AppError::Upstream(_)), ..) => {}
                (Err(err), ..) => return Err(err),
            }
        }
    }
    available.sort_by_key(|(i, _)| *i);
    // Früher Gewolltes füllt höchstens ein Drittel, sonst käme nie etwas Neues.
    let mut room = round.size / 3;
    available.retain(|(_, film)| {
        room -= i64::from(film.source == Source::Yes);
        film.source == Source::Watchlist || room >= 0
    });
    Ok(available.into_iter().map(|(_, film)| film).collect())
}

/// Genres aus `titles` als Nummern.
fn numbers(kind: Kind, names: Option<String>) -> Vec<i64> {
    names.unwrap_or_default().split(", ").filter_map(|name| genre_names(kind).iter().find(|(_, known)| *known == name).map(|(id, _)| *id)).collect()
}

/// Gute Filme von TMDB zu jedem Wunsch, gemischt, ohne `skip` und ohne das, was schon in `have` steht.
async fn at_tmdb(app: &Movies, round: &Round, wishes: &[Vec<i64>], place: &Where, mut skip: HashSet<i64>, have: &[Candidate], shown: usize) -> AppResult<Vec<Candidate>> {
    let size = round.size as usize;
    skip.extend(have.iter().map(|f| f.tmdb_id));
    let mut wishes = wishes.to_vec();
    wishes.iter_mut().for_each(|w| w.sort_unstable());
    wishes.sort();
    wishes.dedup();

    let mut found: HashMap<i64, Vec<i64>> = HashMap::new();
    for bar in BARS {
        for genres in &wishes {
            let (mut films, pages) = app.tmdb.titles_on(round.kind, &place.services, place.buy, genres, bar, 1).await?;
            // Die erste Seite kennt jeder, deshalb kommen zufällige dazu, je mehr Filme, desto mehr Seiten.
            let mut pages: Vec<u32> = (2..=(pages as usize).min(PAGES) as u32).collect();
            for _ in 0..1 + (size + shown) / 20 {
                if pages.is_empty() {
                    break;
                }
                let page = pages.swap_remove(random(app, pages.len()).await?);
                films.extend(app.tmdb.titles_on(round.kind, &place.services, place.buy, genres, bar, page).await?.0);
            }
            found.extend(films.into_iter().filter(|(f, _)| !skip.contains(&f.tmdb_id)).map(|(f, genres)| (f.tmdb_id, genres)));
        }
        if found.len() >= size {
            break;
        }
    }
    let order: Vec<i64> = sqlx::query_scalar("SELECT value FROM json_each(?) ORDER BY random()").bind(serde_json::to_string(&found.keys().collect::<Vec<_>>())?).fetch_all(&app.kit.db).await?;
    Ok(order.into_iter().map(|tmdb_id| Candidate { tmdb_id, genres: found.remove(&tmdb_id).unwrap_or_default(), source: Source::Tmdb }).collect())
}

fn fits(film: &Candidate, wish: &[i64]) -> bool {
    wish.is_empty() || film.genres.iter().any(|g| wish.contains(g))
}

/// Zuerst Vorgemerktes, das zu allen Wünschen passt. Danach kommt jeder reihum mit einem Film dran, damit kein Genre und
/// keine lange Watchlist die anderen verdrängt: am liebsten Vorgemerktes, dann früher Gewolltes, dann, was allen passt.
/// Gezeigt wird in derselben Reihenfolge der Herkunft.
pub(super) fn pick(mut pool: Vec<Candidate>, wishes: &[Vec<i64>], size: usize) -> Vec<Candidate> {
    let for_all = |film: &Candidate| wishes.iter().all(|w| fits(film, w));
    pool.sort_by_key(|f| (f.source, !for_all(f)));
    let mut picked: Vec<Candidate> = pool.extract_if(.., |f| f.source == Source::Watchlist && for_all(f)).collect();
    picked.truncate(size);
    while picked.len() < size {
        let before = picked.len();
        for wish in wishes {
            if picked.len() < size {
                if let Some(at) = pool.iter().position(|f| fits(f, wish)) {
                    picked.push(pool.remove(at));
                }
            }
        }
        if picked.len() == before {
            break;
        }
    }
    picked.sort_by_key(|f| f.source);
    picked
}
