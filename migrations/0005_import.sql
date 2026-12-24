-- Herkunft einer Sichtung. NULL heißt von Hand eingetragen oder nach dem Import geändert.
-- 'letterboxd' ist ein Tagebucheintrag von dort, 'letterboxd-film' nur eine Bewertung ohne Tag.
ALTER TABLE viewings ADD COLUMN source TEXT CHECK (source IN ('imdb', 'letterboxd', 'letterboxd-film'));
-- Kennung aus der Datei, damit ein zweiter Import nichts doppelt anlegt.
ALTER TABLE viewings ADD COLUMN import_key TEXT;
CREATE UNIQUE INDEX viewings_import ON viewings (user_id, import_key) WHERE import_key IS NOT NULL;
CREATE INDEX titles_imdb ON titles (imdb_id);

-- Bestätigte Zuordnungen aus Letterboxd, damit dieselbe Frage nur einmal kommt. year 0 heißt unbekannt.
CREATE TABLE import_matches (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    year INTEGER NOT NULL,
    title_id INTEGER NOT NULL REFERENCES titles(id),
    PRIMARY KEY (user_id, name, year)
) STRICT;
