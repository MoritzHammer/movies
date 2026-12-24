-- „Schaue ich gerade“: dieselbe Zeile wie auf der Watchlist, nur angefangen. NULL heißt vorgemerkt.
ALTER TABLE watchlist ADD COLUMN started_at TEXT;

-- Staffeln einer Serie von TMDB, ohne Specials. complete: Es ist keine weitere Folge angekündigt.
CREATE TABLE title_seasons (
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    season INTEGER NOT NULL CHECK (season > 0),
    air_date TEXT CHECK (air_date IS date(air_date)),
    episodes INTEGER NOT NULL,
    complete INTEGER NOT NULL,
    PRIMARY KEY (title_id, season)
) STRICT;
-- Vorhandene Serien beim nächsten Auffrischen neu holen, damit die Staffeln dazukommen.
UPDATE titles SET tmdb_votes = NULL WHERE kind = 'serie';

-- Ausgeblendete Hinweise. season 0 heißt Film. day ist der Tag des Schauens, bei neuen Staffeln leer:
-- Wird etwas noch einmal gesehen, erscheint es wieder.
CREATE TABLE dismissals (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source TEXT NOT NULL CHECK (source IN ('jellyfin', 'staffel')),
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    tmdb_id INTEGER NOT NULL,
    season INTEGER NOT NULL DEFAULT 0,
    day TEXT NOT NULL DEFAULT '',
    UNIQUE (user_id, source, kind, tmdb_id, season, day)
) STRICT;
