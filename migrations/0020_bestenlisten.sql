-- Name und Plakat zu Filmen der Bestenlisten, gemeinsam für alle Nutzer. Die Listen selbst stehen in src/discover/lists.
CREATE TABLE list_titles (
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    tmdb_id INTEGER NOT NULL,
    title TEXT NOT NULL,
    poster TEXT,
    fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (kind, tmdb_id)
) STRICT, WITHOUT ROWID;
