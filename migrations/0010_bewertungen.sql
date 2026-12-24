-- Bewertungen von IMDb (0 bis 10) und Rotten Tomatoes (Prozent) über OMDb, gemeinsam für alle Nutzer.
-- Eine Zeile ohne Werte heißt: gefragt, aber dort gibt es noch keine.
CREATE TABLE outside_ratings (
    imdb_id TEXT PRIMARY KEY,
    imdb REAL,
    rotten_tomatoes INTEGER,
    fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
) STRICT;
