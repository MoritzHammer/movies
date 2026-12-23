-- Selbst gewähltes Plakat, je Nutzer. Ohne Zeile gilt das Plakat aus titles.
CREATE TABLE poster_choices (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id),
    path TEXT NOT NULL,
    PRIMARY KEY (user_id, title_id)
) STRICT;
