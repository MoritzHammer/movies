-- Nachgetragenes, bei dem nur das Jahr bekannt ist („jahr“) oder gar nichts („offen“). Leer heißt: watched_on ist der genaue Tag.
-- watched_on bleibt immer ein ganzes Datum, damit Sortieren und Rechnen überall geht: beim Jahr der 1. Januar, sonst 0001-01-01.
ALTER TABLE viewings ADD COLUMN vague TEXT CHECK (vague IN ('jahr', 'offen'));

-- So geht es nach außen: „2024-05-01“, „2024“ oder leer.
ALTER TABLE viewings ADD COLUMN watched TEXT GENERATED ALWAYS AS (CASE vague WHEN 'jahr' THEN substr(watched_on, 1, 4) WHEN 'offen' THEN '' ELSE watched_on END) VIRTUAL;

-- Der späteste Tag, an dem es gewesen sein kann. Für die Frage, was damals schon erschienen war: Sonst gälte nach dem
-- Nachtragen jede alte Staffel und jeder alte Teil einer Reihe als neu.
ALTER TABLE viewings ADD COLUMN seen_by TEXT GENERATED ALWAYS AS (CASE vague WHEN 'jahr' THEN max(watched_on, min(substr(watched_on, 1, 4) || '-12-31', substr(created_at, 1, 10))) WHEN 'offen' THEN substr(created_at, 1, 10) ELSE watched_on END) VIRTUAL;

-- „Schon gesehen“ im Filmsucher: welcher Eintrag dabei entstand und welche Zeile dafür von der Watchlist ging, für „Einen zurück“.
ALTER TABLE round_votes ADD COLUMN viewing_id INTEGER REFERENCES viewings(id) ON DELETE SET NULL;
ALTER TABLE round_votes ADD COLUMN watchlist_id INTEGER REFERENCES watchlist(id) ON DELETE SET NULL;
