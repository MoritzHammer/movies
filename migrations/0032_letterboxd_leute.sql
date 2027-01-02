-- Wessen öffentliches Letterboxd gelesen wird, und was dort zuletzt stand. Gemeinsam für alle, die demselben Namen folgen.
CREATE TABLE letterboxd_profiles (
    username TEXT PRIMARY KEY,
    -- Der Name, den die Person dort anzeigt.
    name TEXT NOT NULL,
    checked_at TEXT,
    problem TEXT
) STRICT;

-- Wem ein Nutzer folgt. Das sieht nur er selbst.
CREATE TABLE letterboxd_people (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    username TEXT NOT NULL REFERENCES letterboxd_profiles(username) ON DELETE CASCADE,
    PRIMARY KEY (user_id, username)
) STRICT;
CREATE INDEX letterboxd_people_username ON letterboxd_people (username);

-- Nur was gerade im Feed steht. Was dort verschwindet, verschwindet auch hier.
CREATE TABLE letterboxd_ratings (
    username TEXT NOT NULL REFERENCES letterboxd_profiles(username) ON DELETE CASCADE,
    entry INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    tmdb_id INTEGER NOT NULL,
    title TEXT NOT NULL,
    year INTEGER,
    day TEXT NOT NULL,
    rating INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 10),
    PRIMARY KEY (username, entry)
) STRICT;
