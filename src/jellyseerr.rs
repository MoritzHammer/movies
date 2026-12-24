//! Link zu Jellyseerr. Die App ruft es nie selbst auf, angefragt wird dort mit dem eigenen Konto.

use bauhaus_kit::config::var;

use crate::tmdb::Kind;

#[derive(Clone)]
pub struct Jellyseerr {
    base: String,
}

impl Jellyseerr {
    /// Ohne `JELLYSEERR_URL` gibt es keinen Knopf.
    pub fn from_env() -> Option<Self> {
        var("JELLYSEERR_URL").map(|url| Self::new(&url))
    }

    /// Fehlt `https://`, wird es ergänzt. So wird aus der Adresse nie etwas anderes als eine Webseite.
    pub fn new(url: &str) -> Self {
        let url = url.trim().trim_end_matches('/');
        let web = url.starts_with("https://") || url.starts_with("http://");
        Self { base: if web { url.into() } else { format!("https://{url}") } }
    }

    /// Jellyseerr benutzt dieselben Nummern wie TMDB.
    pub fn link(&self, kind: Kind, tmdb_id: i64) -> String {
        format!("{}/{}/{tmdb_id}", self.base, kind.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_darf_verschieden_geschrieben_sein() {
        for (url, expected) in [
            ("https://anfragen.example", "https://anfragen.example/movie/949"),
            (" anfragen.example/ ", "https://anfragen.example/movie/949"),
            ("http://192.168.1.5:5055/", "http://192.168.1.5:5055/movie/949"),
            ("javascript:alert(1)", "https://javascript:alert(1)/movie/949"),
        ] {
            assert_eq!(Jellyseerr::new(url).link(Kind::Film, 949), expected);
        }
        assert_eq!(Jellyseerr::new("https://anfragen.example").link(Kind::Serie, 1396), "https://anfragen.example/tv/1396");
    }
}
