-- Bis zu vier Lieblingsfilme und vier Lieblingsserien je Nutzer, in eigener Reihenfolge.
CREATE TABLE favorites (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id),
    position INTEGER NOT NULL CHECK (position BETWEEN 1 AND 4),
    PRIMARY KEY (user_id, title_id)
) STRICT;
