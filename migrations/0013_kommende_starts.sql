-- Starttermine von Filmen in Deutschland. start ist der erste Termin weltweit und gilt nur, wenn ein deutscher fehlt.
CREATE TABLE title_dates (
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    what TEXT NOT NULL CHECK (what IN ('kino', 'digital', 'start')),
    day TEXT NOT NULL CHECK (day IS date(day)),
    PRIMARY KEY (title_id, what)
) STRICT;

-- Nachricht am Tag des Starts über ntfy, je Nutzer an ein eigenes Thema. Gemeldet wird, was ab since startet.
CREATE TABLE notices (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    topic TEXT NOT NULL,
    since TEXT NOT NULL
) STRICT;
-- Schon Gemeldetes. season 0 heißt Film.
CREATE TABLE notices_sent (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    what TEXT NOT NULL,
    season INTEGER NOT NULL,
    PRIMARY KEY (user_id, title_id, what, season)
) STRICT;
-- Vorhandene Filme beim nächsten Auffrischen neu holen, damit die Termine dazukommen.
UPDATE titles SET tmdb_votes = NULL WHERE kind = 'film';
