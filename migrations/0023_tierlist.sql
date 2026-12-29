-- Film-Tierlist je Nutzer und Jahr, Jahr 0 steht für alle Jahre. names, layout und removed sind JSON.
-- layout hält je Rang die Nummern von TMDB in eigener Reihenfolge, leer heißt: nach Sternen.
CREATE TABLE tierlists (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    year INTEGER NOT NULL,
    names TEXT NOT NULL,
    layout TEXT NOT NULL,
    removed TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f', 'now')),
    PRIMARY KEY (user_id, year)
) STRICT;
