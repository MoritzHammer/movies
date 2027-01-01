//! Farbe je Plakat für die Hüllen geteilter Regale. Einmal bestimmt, steht sie in `poster_tones`.

use std::{collections::HashMap, time::Duration};

use bauhaus_kit::{tone, AppResult};
use tokio::task::JoinSet;

use crate::Movies;

/// Die Farben aus `tone::of_bytes`, damit aus der Datenbank wieder ein fester Name wird.
const TONES: [&str; 5] = ["red", "green", "blue", "ink", "paper"];
/// Kleinste Größe bei TMDB, für die Farbe reicht sie.
const SIZE: &str = "w92";
const AT_ONCE: usize = 8;
/// So lange wartet ein Aufruf höchstens. Was fehlt, folgt beim nächsten, bis dahin wählt das Regal selbst eine Farbe.
const BUDGET: Duration = Duration::from_secs(3);

pub async fn of(app: &Movies, mut paths: Vec<String>) -> AppResult<HashMap<String, &'static str>> {
    let db = &app.kit.db;
    let known: HashMap<String, String> = sqlx::query_as::<_, (String, String)>("SELECT path, tone FROM poster_tones").fetch_all(db).await?.into_iter().collect();
    let named = |tone: &str| TONES.into_iter().find(|t| *t == tone);
    let mut tones: HashMap<String, &'static str> = paths.iter().filter_map(|p| Some((p.clone(), named(known.get(p)?)?))).collect();
    paths.sort_unstable();
    paths.dedup();
    let mut missing = paths.into_iter().filter(|p| !known.contains_key(p));

    let mut found = Vec::new();
    let mut running = JoinSet::new();
    let _ = tokio::time::timeout(BUDGET, async {
        loop {
            while running.len() < AT_ONCE {
                let Some(path) = missing.next() else { break };
                let tmdb = app.tmdb.clone();
                running.spawn(async move {
                    let (_, bytes) = tmdb.image(SIZE, &path).await.ok()?;
                    let tone = tokio::task::spawn_blocking(move || tone::of_bytes(&bytes)).await.ok()?;
                    Some((path, tone.unwrap_or_default()))
                });
            }
            match running.join_next().await {
                Some(Ok(Some(one))) => found.push(one),
                // TMDB antwortet nicht: Dann hilft es auch nicht, den Rest zu versuchen.
                Some(_) | None => break,
            }
        }
    })
    .await;
    for (path, tone) in found {
        sqlx::query("INSERT INTO poster_tones (path, tone) VALUES (?, ?) ON CONFLICT (path) DO NOTHING").bind(&path).bind(tone).execute(db).await?;
        if !tone.is_empty() {
            tones.insert(path, tone);
        }
    }
    Ok(tones)
}
