-- Selbst gewählte Top 10 je Jahr der Sichtung, Filme und Serien getrennt.
-- Gezeigt wird nur, was in dem Jahr im Tagebuch steht. Räumt der Server einen Titel weg, geht sein Platz mit.
CREATE TABLE top_ten (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    year INTEGER NOT NULL,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position BETWEEN 1 AND 10),
    PRIMARY KEY (user_id, year, title_id)
) STRICT;
CREATE INDEX top_ten_title ON top_ten (title_id);
