-- „Irgendwann vor 2026“: wie „offen“, nur mit einer Grenze. Nach außen steht dann „-2026“ statt leer.
ALTER TABLE viewings ADD COLUMN before_year INTEGER CHECK (before_year IS NULL OR (vague = 'offen' AND before_year BETWEEN 1900 AND 9999));

-- Beide Spalten sind nur berechnet, es gehen keine Daten verloren.
ALTER TABLE viewings DROP COLUMN watched;
ALTER TABLE viewings ADD COLUMN watched TEXT GENERATED ALWAYS AS (CASE vague WHEN 'jahr' THEN substr(watched_on, 1, 4) WHEN 'offen' THEN COALESCE('-' || before_year, '') ELSE watched_on END) VIRTUAL;
ALTER TABLE viewings DROP COLUMN seen_by;
ALTER TABLE viewings ADD COLUMN seen_by TEXT GENERATED ALWAYS AS (CASE vague WHEN 'jahr' THEN max(watched_on, min(substr(watched_on, 1, 4) || '-12-31', substr(created_at, 1, 10)))
    WHEN 'offen' THEN min(COALESCE((before_year - 1) || '-12-31', '9999-12-31'), substr(created_at, 1, 10)) ELSE watched_on END) VIRTUAL;

-- „Nein“ beim Nachtragen: noch nicht gesehen, soll dort nicht wiederkommen.
CREATE TABLE not_seen (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    tmdb_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, kind, tmdb_id)
) STRICT, WITHOUT ROWID;
