//! Impressum und Datenschutzerklärung als HTML. Wer der Betreiber ist, steht in Umgebungsvariablen (`LEGAL_…`), was die App
//! speichert und wohin sie Daten gibt, in `src/legal.json`. `kit/legal.mjs` prüft, ob diese Datei zum Code passt.
//!
//! Die Datei braucht nur serde und serde_json, auch Apps ohne dieses Crate nutzen sie.

use serde::Deserialize;

const PAGE: &str = include_str!("legal.html");
/// Was das Kit selbst speichert, gilt für jede App.
const KIT: &str = include_str!("legal-kit.json");

fn escape(raw: &str) -> String {
    raw.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Links zu beiden Seiten. Gehört auf jede Seite, die ohne Anmeldung erreichbar ist. `base` ist `/ext`, wenn das Kit sie ausliefert.
pub fn footer(base: &str) -> String {
    let base = escape(base);
    format!(r#"  <footer class="wrap legal-links"><a href="{base}/impressum">Impressum</a><a href="{base}/datenschutz">Datenschutz</a></footer>"#)
}

/// Betreiber der App. Steht nie im Repository, weil es eine Privatadresse sein kann.
#[derive(Debug, Clone, Default)]
pub struct Operator {
    pub name: Option<String>,
    /// Ladungsfähige Anschrift, Zeilen mit Komma getrennt. Ein Postfach genügt nicht.
    pub address: Option<String>,
    pub email: Option<String>,
    /// Nach wie vielen Tagen der Proxy seine Protokolle löscht, 0 ohne Protokoll.
    pub log_days: Option<u32>,
}

impl Operator {
    /// Liest `LEGAL_NAME`, `LEGAL_ADDRESS`, `LEGAL_EMAIL` und `LEGAL_LOG_DAYS`. Leer gilt wie nicht gesetzt.
    pub fn from_env() -> Result<Self, String> {
        let var = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let log_days = var("LEGAL_LOG_DAYS")
            .map(|raw| raw.parse().map_err(|_| format!("LEGAL_LOG_DAYS muss eine Anzahl von Tagen sein, erhalten: '{raw}'")))
            .transpose()?;
        Ok(Self { name: var("LEGAL_NAME"), address: var("LEGAL_ADDRESS"), email: var("LEGAL_EMAIL"), log_days })
    }

    /// Umgebungsvariablen, die für vollständige Seiten noch fehlen.
    pub fn missing(&self) -> Vec<&'static str> {
        let given = [
            ("LEGAL_NAME", self.name.is_some()),
            ("LEGAL_ADDRESS", self.address.is_some()),
            ("LEGAL_EMAIL", self.email.as_deref().is_some_and(|m| m.contains('@'))),
            ("LEGAL_LOG_DAYS", self.log_days.is_some()),
        ];
        given.into_iter().filter(|(_, ok)| !ok).map(|(name, _)| name).collect()
    }

    fn contact(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        lines.extend(self.name.as_deref().map(escape));
        lines.extend(self.address.iter().flat_map(|a| a.split(',')).map(|l| escape(l.trim())));
        lines.extend(self.email.as_deref().map(|m| format!(r#"E-Mail: <a href="mailto:{0}">{0}</a>"#, escape(m))));
        if lines.is_empty() {
            return p("Der Betreiber hat hier noch nichts eingetragen.");
        }
        format!("<address class=\"body-copy\">{}</address>", lines.join("<br>"))
    }
}

/// Inhalt von `src/legal.json`, Aufbau siehe README des Kits.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facts {
    /// Gibt es Seiten ohne Anmeldung?
    pub public: bool,
    /// Bausteine des Kits, die eigene Angaben mitbringen: `shares`, `notify`.
    #[serde(default)]
    uses: Vec<String>,
    data: Vec<Data>,
    #[serde(default)]
    services: Vec<Service>,
    #[serde(default)]
    storage: Vec<Stored>,
    /// Fremde Adressen im Code, zu denen die App nichts überträgt. Nur für die Prüfung.
    #[serde(default, rename = "links")]
    _links: Vec<String>,
    rights: Rights,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rights {
    /// Wo man seine Daten bekommt und wo man sie löscht.
    export: String,
    delete: String,
}

#[derive(Deserialize)]
struct KitFacts {
    data: Vec<Data>,
    services: Vec<Service>,
    storage: Vec<Stored>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Basis {
    Vertrag,
    Interesse,
    Einwilligung,
    Pflicht,
}

impl Basis {
    fn text(self) -> &'static str {
        match self {
            Self::Vertrag => "Art. 6 Abs. 1 Buchstabe b DSGVO: nötig, damit die App tut, wofür du sie nutzt",
            Self::Interesse => "Art. 6 Abs. 1 Buchstabe f DSGVO: berechtigtes Interesse am genannten Zweck",
            Self::Einwilligung => "Art. 6 Abs. 1 Buchstabe a DSGVO: deine Einwilligung, die du jederzeit für die Zukunft widerrufen kannst",
            Self::Pflicht => "Art. 6 Abs. 1 Buchstabe c DSGVO: gesetzliche Pflicht",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    uses: Option<String>,
    what: String,
    why: String,
    basis: Basis,
    keep: String,
    /// Betrifft auch Besucher ohne Anmeldung.
    #[serde(default)]
    visitors: bool,
    /// Nur für die Prüfung.
    #[serde(default, rename = "tables")]
    _tables: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum From {
    Server,
    Browser,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Service {
    uses: Option<String>,
    name: String,
    who: String,
    #[serde(rename = "where")]
    place: String,
    from: From,
    why: String,
    gets: String,
    /// Warum der Browser den Dienst direkt fragt, statt dass der eigene Server es tut.
    reason: Option<String>,
    /// Nur für die Prüfung.
    #[serde(default, rename = "hosts")]
    _hosts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    key: String,
    why: String,
    /// Nur für die Prüfung: `cookie`, sonst Speicher des Browsers.
    #[serde(default, rename = "kind")]
    _kind: String,
}

fn p(text: &str) -> String {
    format!("<p class=\"body-copy\">{}</p>", escape(text))
}

fn h2(text: &str) -> String {
    format!("<h2 class=\"panel-title\">{}</h2>", escape(text))
}

/// Ein Absatz je Sache: fetter Name, darunter Angaben mit Bezeichnung.
fn entry(title: &str, rows: &[(&str, &str)]) -> String {
    let rows: Vec<String> = rows.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{}: {}.", escape(k), escape(v.trim_end_matches('.')))).collect();
    format!("<li class=\"body-copy\"><strong>{}</strong><br>{}</li>", escape(title), rows.join("<br>"))
}

fn list(items: impl Iterator<Item = String>) -> String {
    format!("<ul class=\"stack\">{}</ul>", items.collect::<String>())
}

fn page(base: &str, title: &str, parts: &[String]) -> String {
    // Der Inhalt kommt zuletzt, sonst könnte darin selbst ein Platzhalter stehen.
    PAGE.replace("{{title}}", title).replace("{{footer}}", &footer(base)).replace("{{body}}", &parts.join("\n"))
}

impl Facts {
    /// Liest `src/legal.json` und ergänzt, was das Kit selbst speichert.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut own: Self = serde_json::from_str(raw).map_err(|err| format!("legal.json: {err}"))?;
        let kit: KitFacts = serde_json::from_str(KIT).map_err(|err| format!("legal-kit.json: {err}"))?;
        let used = |uses: &Option<String>| uses.as_ref().is_none_or(|u| own.uses.contains(u));
        let data: Vec<_> = kit.data.into_iter().filter(|d| used(&d.uses)).collect();
        let services: Vec<_> = kit.services.into_iter().filter(|s| used(&s.uses)).collect();
        own.data.splice(0..0, data);
        own.services.extend(services);
        own.storage.extend(kit.storage);
        Ok(own)
    }

    pub fn imprint(&self, operator: &Operator, base: &str) -> String {
        let intro = if self.public { "Angaben nach § 18 Abs. 1 Medienstaatsvertrag und § 5 Digitale-Dienste-Gesetz." } else { "Diese App ist nur für einen privaten Kreis gedacht." };
        page(base, "Impressum", &[p(intro), h2("Betreiber"), operator.contact()])
    }

    pub fn privacy(&self, operator: &Operator, base: &str) -> String {
        let logs = match operator.log_days {
            Some(0) => "Der Webserver vor der App führt kein Protokoll über Aufrufe.".to_string(),
            Some(1) => "Der Webserver vor der App protokolliert Aufrufe mit IP-Adresse, um Fehler und Angriffe zu erkennen. Die Protokolle werden nach einem Tag gelöscht.".to_string(),
            Some(days) => format!("Der Webserver vor der App protokolliert Aufrufe mit IP-Adresse, um Fehler und Angriffe zu erkennen. Die Protokolle werden nach {days} Tagen gelöscht."),
            None => "Der Webserver vor der App kann Aufrufe mit IP-Adresse protokollieren, um Fehler und Angriffe zu erkennen. Wie lange, erfährst du beim Betreiber.".to_string(),
        };
        let data = |visitors: bool| {
            list(self.data.iter().filter(|d| d.visitors == visitors).map(|d| entry(&d.what, &[("Zweck", &d.why), ("Rechtsgrundlage", d.basis.text()), ("Dauer", &d.keep)])))
        };
        let services = if self.services.is_empty() {
            p("Die App gibt keine Daten an andere weiter.")
        } else {
            list(self.services.iter().map(|s| {
                let way = match s.from {
                    From::Browser => "Dein Browser fragt den Dienst direkt, er erfährt also deine IP-Adresse",
                    From::Server => "Der Server der App fragt den Dienst, deine IP-Adresse erfährt er dabei nicht",
                };
                entry(&s.name, &[("Anbieter", &s.who), ("Sitz", &s.place), ("Zweck", &s.why), ("Erhält", &s.gets), ("Weg", way), ("Grund für den direkten Weg", s.reason.as_deref().unwrap_or(""))])
            }))
        };
        page(
            base,
            "Datenschutz",
            &[
                h2("Verantwortlich"),
                operator.contact(),
                h2("Wenn du eine Seite öffnest"),
                data(true),
                p(&logs),
                h2("Wenn du die App mit Anmeldung nutzt"),
                data(false),
                p("In Sicherungen bleibt Gelöschtes, bis neuere sie ersetzen."),
                h2("Wer Daten bekommt"),
                services,
                h2("Was auf deinem Gerät gespeichert wird"),
                p("Gespeichert wird nur, was für Funktionen nötig ist, die du nutzt (§ 25 Abs. 2 Nr. 2 TDDDG). Es gibt keine Werbung und keine Auswertung deines Verhaltens. Du löschst es, indem du in deinem Browser die Daten dieser Seite löschst."),
                list(self.storage.iter().map(|s| format!("<li class=\"body-copy\"><strong>{}</strong>: {}</li>", escape(&s.key), escape(&s.why)))),
                h2("Deine Rechte"),
                p("Du kannst Auskunft über deine Daten verlangen, sie berichtigen, löschen, einschränken und dir geben lassen (Art. 15 bis 20 DSGVO). Schreib dafür dem Betreiber."),
                p("Stützt sich etwas auf ein berechtigtes Interesse, kannst du aus Gründen, die sich aus deiner besonderen Situation ergeben, widersprechen (Art. 21 DSGVO)."),
                p(&format!("Mit Anmeldung geht es auch selbst. Daten mitnehmen: {}. Alles löschen: {}.", self.rights.export, self.rights.delete)),
                p("Du kannst dich bei einer Datenschutz-Aufsichtsbehörde beschweren, zum Beispiel an deinem Wohnort."),
                p("Automatische Entscheidungen über dich trifft die App nicht."),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = r#"{ "public": true, "uses": ["shares"],
        "data": [{ "what": "Filme <b>", "why": "Tagebuch", "basis": "vertrag", "keep": "Bis du sie löschst", "tables": ["films"] }],
        "services": [{ "name": "TMDB", "hosts": ["image.tmdb.org"], "who": "TMDB", "where": "USA", "from": "browser", "why": "Plakate", "gets": "Adresse des Plakats", "reason": "Zu viele Bilder" }],
        "rights": { "export": "Einstellungen, Werkzeuge", "delete": "Einstellungen, Konto" } }"#;

    #[test]
    fn seiten_nennen_betreiber_daten_und_dienste() {
        let facts = Facts::parse(APP).unwrap();
        let operator = Operator { name: Some("Erika {{footer}}".into()), address: Some("Weg 1, 12345 Ort".into()), email: Some("e@example.org".into()), log_days: Some(7) };
        assert!(operator.missing().is_empty());
        let imprint = facts.imprint(&operator, "/ext");
        assert!(imprint.contains("Erika {{footer}}<br>Weg 1<br>12345 Ort<br>E-Mail: <a href=\"mailto:e@example.org\">"), "{imprint}");
        let privacy = facts.privacy(&operator, "/ext");
        for text in ["Filme &lt;b&gt;", "nach 7 Tagen", "USA", "Buchstabe f", "Empfehlungen zu einem geteilten Regal", "mh_theme", "Aufsichtsbehörde", "href=\"/ext/impressum\""] {
            assert!(privacy.contains(text), "{text}");
        }
        assert!(!privacy.contains("Push-Dienst"), "nur genutzte Bausteine");
    }

    #[test]
    fn fehlendes_faellt_auf() {
        assert_eq!(Operator::default().missing(), ["LEGAL_NAME", "LEGAL_ADDRESS", "LEGAL_EMAIL", "LEGAL_LOG_DAYS"]);
        assert!(Facts::parse(r#"{ "public": true, "data": [] }"#).unwrap_err().contains("rights"));
        assert!(Facts::parse(&APP.replace("vertrag", "egal")).is_err());
        assert!(Facts::parse(APP).unwrap().imprint(&Operator::default(), "/ext").contains("noch nichts eingetragen"));
    }
}
