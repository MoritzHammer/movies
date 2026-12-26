-- Angefangene Serien, die gerade ruhen oder nicht weitergehen. Gilt nur mit started_at, NULL heißt: läuft.
ALTER TABLE watchlist ADD COLUMN state TEXT CHECK (state IN ('pausiert', 'abgebrochen'));
