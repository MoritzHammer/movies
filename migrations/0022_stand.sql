-- Wo man bei etwas Angefangenem gerade ist: bei Serien Staffel und Folge, dazu bei allem die Minute.
ALTER TABLE watchlist ADD COLUMN at_season INTEGER CHECK (at_season BETWEEN 1 AND 999);
ALTER TABLE watchlist ADD COLUMN at_episode INTEGER CHECK (at_episode BETWEEN 1 AND 9999);
ALTER TABLE watchlist ADD COLUMN at_minute INTEGER CHECK (at_minute BETWEEN 1 AND 999);
-- Letzte Sichtung überhaupt, als der Stand gemerkt wurde. Spätere machen ihn hinfällig.
ALTER TABLE watchlist ADD COLUMN at_viewing INTEGER;

-- Was davon noch gilt: nur bei Angefangenem, und nur solange diese Staffel, eine spätere oder das Ganze nicht danach
-- als gesehen eingetragen wurde. Löscht man den Eintrag wieder, ist der Stand zurück.
CREATE VIEW positions AS
SELECT w.id AS watchlist_id, w.at_season, w.at_episode, w.at_minute FROM watchlist w
WHERE w.deleted_at IS NULL AND w.started_at IS NOT NULL AND (w.at_episode IS NOT NULL OR w.at_minute IS NOT NULL)
    AND NOT EXISTS (SELECT 1 FROM viewings v WHERE v.user_id = w.user_id AND v.title_id = w.title_id AND v.deleted_at IS NULL
        AND v.id > w.at_viewing AND (w.at_season IS NULL OR v.season IS NULL OR v.season >= w.at_season));
