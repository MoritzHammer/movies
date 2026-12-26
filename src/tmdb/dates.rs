//! Starttermine von Filmen in Deutschland.

use serde::Deserialize;

#[derive(Deserialize)]
pub struct Releases {
    results: Vec<Country>,
}

#[derive(Deserialize)]
struct Country {
    iso_3166_1: String,
    release_dates: Vec<Release>,
}

#[derive(Deserialize)]
struct Release {
    release_date: String,
    /// 1 Premiere, 2 und 3 Kino, 4 digital, 5 auf Scheibe, 6 Fernsehen
    #[serde(rename = "type")]
    kind: i64,
}

/// Der jeweils erste Termin in Deutschland. Ohne Kinostart hier zählt der erste Termin überhaupt,
/// außer der Film ist dann schon digital da.
pub fn dates(first: Option<&str>, releases: Option<Releases>) -> Vec<(&'static str, String)> {
    let german: Vec<Release> = releases.into_iter().flat_map(|r| r.results).filter(|c| c.iso_3166_1 == "DE").flat_map(|c| c.release_dates).collect();
    let earliest = |kinds: &[i64]| german.iter().filter(|r| kinds.contains(&r.kind)).filter_map(|r| r.release_date.get(..10)).min().map(str::to_string);
    let (cinema, digital) = (earliest(&[2, 3]), earliest(&[4]));
    let first = first.filter(|day| day.len() == 10).map(str::to_string);
    let start = first.filter(|day| cinema.is_none() && digital.as_ref().is_none_or(|d| day < d));
    [("kino", cinema), ("digital", digital), ("start", start)].into_iter().filter_map(|(what, day)| Some((what, day?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deutscher_termin_vor_dem_ersten_weltweit() {
        let find = |first: &str, german: &[(&str, i64)]| {
            let days: Vec<_> = german.iter().map(|(day, kind)| serde_json::json!({ "release_date": format!("{day}T00:00:00.000Z"), "type": kind })).collect();
            let releases = serde_json::json!({ "results": [{ "iso_3166_1": "US", "release_dates": [{ "release_date": "2020-01-01T00:00:00.000Z", "type": 3 }] }, { "iso_3166_1": "DE", "release_dates": days }] });
            dates(Some(first), Some(serde_json::from_value(releases).unwrap())).into_iter().map(|(what, day)| format!("{what} {day}")).collect::<Vec<_>>()
        };
        // Die Premiere zählt nicht, eine Wiederaufführung auch nicht.
        assert_eq!(find("2026-01-01", &[("2026-03-01", 3), ("2026-02-01", 1), ("2030-01-01", 3), ("2026-06-01", 4)]), ["kino 2026-03-01", "digital 2026-06-01"]);
        assert_eq!(find("2026-01-01", &[("2026-06-01", 4)]), ["digital 2026-06-01", "start 2026-01-01"]);
        assert_eq!(find("2026-01-01", &[("2026-01-01", 4)]), ["digital 2026-01-01"]);
        assert!(find("", &[]).is_empty());
    }
}
