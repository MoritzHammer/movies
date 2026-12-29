-- Watchlist für ein bestimmtes Jahr, nach dem Vorbild der Leseliste in der Bibliothek.
-- Ob etwas davon gesehen ist, ergibt sich aus dem Tagebuch und wird nicht gespeichert.
CREATE TABLE year_list (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    year INTEGER NOT NULL,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    added_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT,
    UNIQUE (user_id, year, title_id)
) STRICT;
CREATE INDEX year_list_title ON year_list (title_id);
