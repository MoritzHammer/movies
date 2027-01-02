-- Filmreihe bei TMDB. NULL heißt: noch nie gefragt, das Auffrischen holt es nach. 0 heißt: gehört zu keiner.
ALTER TABLE titles ADD COLUMN saga_id INTEGER;
CREATE INDEX titles_saga ON titles (saga_id);

-- Filmreihen, von denen jemand etwas gesehen hat, gemeinsam für alle Nutzer. id ist die Nummer bei TMDB.
CREATE TABLE sagas (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
) STRICT;

-- Alle Filme einer Reihe mit Datum, auch solche, die niemand eingetragen hat. part zählt nach Erscheinen.
CREATE TABLE saga_films (
    saga_id INTEGER NOT NULL REFERENCES sagas(id) ON DELETE CASCADE,
    tmdb_id INTEGER NOT NULL,
    part INTEGER NOT NULL,
    title TEXT NOT NULL,
    poster TEXT,
    day TEXT NOT NULL CHECK (day IS date(day)),
    PRIMARY KEY (saga_id, tmdb_id)
) STRICT, WITHOUT ROWID;
