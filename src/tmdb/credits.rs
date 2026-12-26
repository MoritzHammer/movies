//! Besetzung und Regie. Filme und Serien nennen sie bei TMDB verschieden.

use serde::{Deserialize, Serialize};

use super::is_image_path;

/// So viele Personen der Besetzung je Titel, die wichtigsten zuerst.
const MAX_CAST: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub photo: Option<String>,
    /// regie, idee oder besetzung
    pub role: String,
    pub character: Option<String>,
}

#[derive(Deserialize)]
pub struct Credits {
    #[serde(default)]
    cast: Vec<RawPerson>,
    #[serde(default)]
    crew: Vec<RawPerson>,
}

#[derive(Deserialize)]
pub struct RawPerson {
    id: i64,
    name: Option<String>,
    profile_path: Option<String>,
    character: Option<String>,
    /// Bei Serien, über alle Staffeln.
    #[serde(default)]
    roles: Vec<Role>,
    job: Option<String>,
    order: Option<i64>,
}

#[derive(Deserialize)]
struct Role {
    character: Option<String>,
}

impl RawPerson {
    fn into_person(self, role: &str) -> Option<Person> {
        let text = |t: Option<String>| t.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        let character = text(self.character).or_else(|| self.roles.into_iter().find_map(|r| text(r.character)));
        Some(Person { id: self.id, name: text(self.name)?, photo: self.profile_path.filter(|p| is_image_path(p)), role: role.into(), character })
    }
}

/// Erst Regie oder Serienidee, dann die Besetzung.
pub fn people(credits: Option<Credits>, created_by: Vec<RawPerson>) -> Vec<Person> {
    let (mut cast, crew) = credits.map(|c| (c.cast, c.crew)).unwrap_or_default();
    cast.sort_by_key(|p| p.order.unwrap_or(i64::MAX));
    let directors = crew.into_iter().filter(|p| p.job.as_deref() == Some("Director")).filter_map(|p| p.into_person("regie"));
    let creators = created_by.into_iter().filter_map(|p| p.into_person("idee"));
    directors.chain(creators).chain(cast.into_iter().filter_map(|p| p.into_person("besetzung")).take(MAX_CAST)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn film_und_serie_kommen_auf_dieselbe_form() {
        let film = json!({ "cast": [
            { "id": 2, "name": "Zweite", "order": 1, "character": "" }, { "id": 1, "name": "Erste", "order": 0, "character": "Chefin", "profile_path": "/a.jpg" }, { "id": 3, "name": null }],
            "crew": [{ "id": 4, "name": "Kamera", "job": "Director of Photography" }, { "id": 1, "name": "Erste", "job": "Director", "profile_path": "javascript:x" }] });
        let short = |list: Vec<Person>| list.into_iter().map(|p| (p.id, p.role, p.character, p.photo)).collect::<Vec<_>>();
        assert_eq!(short(people(Some(serde_json::from_value(film).unwrap()), vec![])), [
            (1, "regie".into(), None, None),
            (1, "besetzung".into(), Some("Chefin".into()), Some("/a.jpg".into())),
            (2, "besetzung".into(), None, None),
        ]);
        let show = json!({ "cast": [{ "id": 5, "name": "Dritte", "order": 0, "roles": [{ "character": "Jana" }, { "character": "Ulla" }] }] });
        let creators = serde_json::from_value(json!([{ "id": 6, "name": "Vierte" }])).unwrap();
        assert_eq!(short(people(Some(serde_json::from_value(show).unwrap()), creators)), [(6, "idee".into(), None, None), (5, "besetzung".into(), Some("Jana".into()), None)]);
        assert!(people(None, vec![]).is_empty());
    }
}
