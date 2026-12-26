//! Titel aus einer IPTV-Liste vergleichbar machen. Anbieter schreiben sie etwa als „DE - Heat (1995) 4K“.

const TAGS: &[&str] = &["4K", "8K", "UHD", "FHD", "HD", "SD", "HDR", "HDR10", "HEVC", "LQ", "HQ", "CAM", "TS", "MULTI", "MULTISUB", "MULTI-SUB", "DUAL", "GERMAN", "DE", "DV", "IMAX"];
const SEPARATORS: &[&str] = &[" - ", " – ", "|", "┃", "▎"];

/// Ohne Satzzeichen, Leerzeichen und Großschreibung, Umlaute ausgeschrieben.
pub fn plain(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.to_lowercase().chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            'à' | 'á' | 'â' | 'ã' | 'å' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ø' => out.push('o'),
            'ù' | 'ú' | 'û' => out.push('u'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn year(text: &str) -> Option<i64> {
    let digits = text.get(..4)?;
    let year = digits.parse().ok().filter(|y| (1900..2100).contains(y))?;
    (text.len() == 4 || !text.as_bytes()[4].is_ascii_digit()).then_some(year)
}

/// Schneidet [so] und (so) Eingeklammertes heraus. Ein Jahr darin kommt zurück.
fn without_brackets(name: &str) -> (String, Option<i64>) {
    let (mut out, mut inside, mut found, mut depth) = (String::new(), String::new(), None, 0);
    for c in name.chars() {
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                inside.clear();
            }
            ')' | ']' | '}' if depth > 0 => {
                depth -= 1;
                found = year(inside.trim()).or(found);
                inside.clear();
                out.push(' ');
            }
            c if depth > 0 => inside.push(c),
            c => out.push(c),
        }
    }
    (out, found)
}

/// Der Rest hinter einem Kürzel wie „DE - “, „|DE|“ oder „4K-DE | “.
fn after_prefix(name: &str) -> Option<&str> {
    let (at, sep) = SEPARATORS.iter().filter_map(|s| name.find(s).map(|at| (at, *s))).min()?;
    let head = name[..at].trim();
    let short = head.chars().count() <= 10 && (head.is_empty() && !sep.starts_with(' ') || head.len() > 1);
    let code = head.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || " +-/".contains(c));
    let rest = name[at + sep.len()..].trim();
    (short && code && !rest.is_empty()).then_some(rest)
}

/// Alle Lesarten eines Namens mit dem Jahr darin. Lieber eine zu viel: „Blade Runner 2049“ trägt kein Jahr, „Heat 1995“ schon.
pub fn readings(name: &str) -> Vec<(String, Option<i64>)> {
    let (clean, in_brackets) = without_brackets(name);
    let mut out: Vec<(String, Option<i64>)> = vec![];
    let mut add = |text: &str, year| {
        let entry = (plain(text), year);
        if !entry.0.is_empty() && !out.contains(&entry) {
            out.push(entry);
        }
    };
    let mut rest = Some(clean.trim());
    for _ in 0..4 {
        let Some(text) = rest else { break };
        let mut words: Vec<&str> = text.split_whitespace().collect();
        while words.len() > 1 && TAGS.contains(&words[words.len() - 1]) {
            words.pop();
        }
        add(&words.join(" "), in_brackets);
        if let (true, None, Some(year)) = (words.len() > 1, in_brackets, words.last().and_then(|w| year(w))) {
            words.pop();
            add(&words.join(" "), Some(year));
        }
        rest = after_prefix(text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namen_der_anbieter() {
        for (name, expected) in [
            ("Heat (1995)", ("heat", Some(1995))),
            ("DE - Heat (1995) 4K", ("heat", Some(1995))),
            ("|DE| Heat 1995 HD", ("heat", Some(1995))),
            ("4K-DE | Heat [MULTI-SUB]", ("heat", None)),
            ("[DE] Das Leben der Anderen - 2006", ("daslebenderanderen", Some(2006))),
            ("Blade Runner 2049 (2017)", ("bladerunner2049", Some(2017))),
            ("Blade Runner 2049", ("bladerunner2049", None)),
            ("DE - Für Elise", ("fuerelise", None)),
            ("RED - Älter, Härter, Besser", ("redaelterhaerterbesser", None)),
            ("M - Eine Stadt sucht einen Mörder", ("meinestadtsuchteinenmoerder", None)),
            ("1917", ("1917", None)),
            ("Amélie", ("amelie", None)),
        ] {
            assert!(readings(name).contains(&(expected.0.to_string(), expected.1)), "{name}: {:?}", readings(name));
        }
        assert!(readings(" () | ").is_empty());
        assert_eq!((year("2019-05-01"), year("20190"), year("0"), year("ä199")), (Some(2019), None, None, None));
    }
}
