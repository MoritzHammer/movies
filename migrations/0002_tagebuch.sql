-- Ersetzt das Beispiel aus der Vorlage durch Filme und Tagebuch.
DROP TABLE entries;

-- Filmdaten von TMDB, gemeinsam für alle Nutzer. TMDB zählt Filme und Serien getrennt, daher kind.
CREATE TABLE titles (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    tmdb_id INTEGER NOT NULL,
    imdb_id TEXT,
    title TEXT NOT NULL,
    original_title TEXT NOT NULL,
    year INTEGER,
    poster TEXT,
    fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (kind, tmdb_id)
) STRICT;
CREATE INDEX titles_fetched ON titles (fetched_at);

-- Eine Zeile je Sichtung: Zweimal gesehen heißt zwei Zeilen, jede mit eigener Bewertung.
CREATE TABLE viewings (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id),
    watched_on TEXT NOT NULL CHECK (watched_on IS date(watched_on)),
    rating INTEGER CHECK (rating BETWEEN 1 AND 10),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    deleted_at TEXT
) STRICT;
CREATE INDEX viewings_user ON viewings (user_id, watched_on);
