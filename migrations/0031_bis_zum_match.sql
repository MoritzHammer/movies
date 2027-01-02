-- „Bis zum Match“: Die Runde hat kein festes Ende, sondern holt Filme nach, bis alle zu demselben Ja sagen. size ist dann
-- die Zahl der Filme, die auf einmal dazukommen.
ALTER TABLE rounds ADD COLUMN until_match INTEGER NOT NULL DEFAULT 0 CHECK (until_match IN (0, 1));
-- 1: das Match, das die Runde gerade beendet. 2: ein früheres Match, nach dem weitergesucht wurde.
ALTER TABLE round_films ADD COLUMN matched INTEGER NOT NULL DEFAULT 0 CHECK (matched IN (0, 1, 2));
