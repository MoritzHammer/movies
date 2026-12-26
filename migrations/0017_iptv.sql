-- Filme und Serien des IPTV-Anbieters, einmal am Tag ersetzt. name ist vereinfacht, 0 heißt: fehlt dort.
CREATE TABLE iptv_titles (
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    name TEXT NOT NULL,
    year INTEGER NOT NULL,
    tmdb_id INTEGER NOT NULL,
    PRIMARY KEY (kind, name, year, tmdb_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX iptv_titles_tmdb ON iptv_titles (kind, tmdb_id) WHERE tmdb_id > 0;

-- Eine einzige Zeile: wann zuletzt geholt und was dabei schiefging.
CREATE TABLE iptv_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    tried_at TEXT NOT NULL,
    fetched_at TEXT,
    films INTEGER NOT NULL DEFAULT 0,
    shows INTEGER NOT NULL DEFAULT 0,
    problem TEXT
) STRICT;
