-- Laufzeit in Minuten, bei Serien je Folge.
ALTER TABLE titles ADD COLUMN runtime INTEGER;
-- Vorhandene Titel beim nächsten Auffrischen neu holen, damit die Laufzeit dazukommt.
UPDATE titles SET tmdb_votes = NULL;
