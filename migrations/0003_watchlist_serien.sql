-- Bewertung und Zahl der Staffeln von TMDB. NULL heißt: noch nicht geholt, das Auffrischen trägt sie nach.
ALTER TABLE titles ADD COLUMN tmdb_rating REAL;
ALTER TABLE titles ADD COLUMN tmdb_votes INTEGER;
ALTER TABLE titles ADD COLUMN seasons INTEGER;

-- season: NULL heißt Film oder ganze Serie.
ALTER TABLE viewings ADD COLUMN season INTEGER CHECK (season > 0);
ALTER TABLE viewings ADD COLUMN note TEXT;

-- Höchstens eine Zeile je Nutzer und Titel. Wieder hinzufügen belebt die alte Zeile.
CREATE TABLE watchlist (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    deleted_at TEXT,
    UNIQUE (user_id, title_id)
) STRICT;
