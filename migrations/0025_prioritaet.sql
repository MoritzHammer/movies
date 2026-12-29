-- Wie bald man etwas sehen will, 10 heißt: als Nächstes. Gilt nur, solange der Titel vorgemerkt ist.
ALTER TABLE watchlist ADD COLUMN priority INTEGER CHECK (priority BETWEEN 1 AND 10);

-- Wer einen Titel entfernt und später neu vormerkt, fängt ohne Priorität an. „Rückgängig“ ändert created_at nicht
-- und behält sie. Ein im selben Schritt neu gesetzter Wert bleibt.
CREATE TRIGGER watchlist_clear_priority AFTER UPDATE OF created_at ON watchlist
WHEN OLD.deleted_at IS NOT NULL AND NEW.deleted_at IS NULL AND NEW.priority IS OLD.priority AND NEW.priority IS NOT NULL
BEGIN
    UPDATE watchlist SET priority = NULL WHERE id = NEW.id;
END;

-- Dasselbe für Gesehenes: wie bald man es noch einmal sehen will. day und at_viewing halten fest, wann das vergeben wurde.
CREATE TABLE rewatch (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    priority INTEGER NOT NULL CHECK (priority BETWEEN 1 AND 10),
    day TEXT NOT NULL DEFAULT (date('now', 'localtime')),
    at_viewing INTEGER NOT NULL,
    PRIMARY KEY (user_id, title_id)
) STRICT;

-- Was davon noch gilt: nur bei Gesehenem, das nicht auf der Watchlist steht, und nur bis zur nächsten Sichtung.
-- Nachgetragene ältere Sichtungen zählen nicht. Löscht man die neue Sichtung wieder, ist die Priorität zurück.
-- Sind alle Sichtungen von damals gelöscht, gilt sie auch für neu Eingetragenes nicht mehr.
CREATE VIEW rewatches AS
SELECT r.user_id, r.title_id, r.priority FROM rewatch r
WHERE EXISTS (SELECT 1 FROM viewings v WHERE v.user_id = r.user_id AND v.title_id = r.title_id AND v.deleted_at IS NULL AND v.id <= r.at_viewing)
    AND NOT EXISTS (SELECT 1 FROM watchlist w WHERE w.user_id = r.user_id AND w.title_id = r.title_id AND w.deleted_at IS NULL)
    AND NOT EXISTS (SELECT 1 FROM viewings v WHERE v.user_id = r.user_id AND v.title_id = r.title_id AND v.deleted_at IS NULL
        AND v.id > r.at_viewing AND v.watched_on >= r.day);
