-- „Finde Film“ und „Finde Serie“: Genres wählen, dann durch Vorschläge wischen, in der Gruppe (group_id), mit einem Gast
-- (hash) oder allein (beides leer). Der Gast hat nur den Link. Der steht als Prüfsumme (hash) und für
-- den, der ihn verschickt hat, verschlüsselt (sealed) da. drawn_at leer heißt: Es werden noch Genres gewählt.
-- size ist die Zahl der Filme. buy heißt: Leihen und Kaufen zählt auch, die eigenen Dienste sind dann egal.
CREATE TABLE rounds (
    id INTEGER PRIMARY KEY,
    group_id INTEGER REFERENCES groups(id) ON DELETE CASCADE,
    started_by INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    hash TEXT,
    sealed TEXT,
    buy INTEGER NOT NULL DEFAULT 0 CHECK (buy IN (0, 1)),
    size INTEGER NOT NULL DEFAULT 10 CHECK (size BETWEEN 1 AND 50),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    expires_at TEXT NOT NULL,
    drawn_at TEXT,
    ended_at TEXT,
    CHECK (group_id IS NULL OR hash IS NULL)
) STRICT;
CREATE UNIQUE INDEX rounds_open ON rounds (group_id) WHERE ended_at IS NULL AND group_id IS NOT NULL;
CREATE UNIQUE INDEX rounds_open_own ON rounds (started_by, hash IS NULL) WHERE ended_at IS NULL AND group_id IS NULL;
CREATE INDEX rounds_hash ON rounds (hash);

-- Wer mitmacht. user_id leer heißt: der Gast. genres ist eine Liste mit Nummern von TMDB, leer heißt: egal.
-- stopped heißt: hat vor dem letzten Film aufgehört.
CREATE TABLE round_people (
    id INTEGER PRIMARY KEY,
    round_id INTEGER NOT NULL REFERENCES rounds(id) ON DELETE CASCADE,
    user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
    genres TEXT NOT NULL CHECK (json_valid(genres)),
    stopped INTEGER NOT NULL DEFAULT 0 CHECK (stopped IN (0, 1))
) STRICT;
CREATE UNIQUE INDEX round_people_once ON round_people (round_id, COALESCE(user_id, 0));

-- Die vorgeschlagenen Filme, für alle dieselben. offers nennt die Anbieter mit ihrer Nummer bei TMDB.
CREATE TABLE round_films (
    round_id INTEGER NOT NULL REFERENCES rounds(id) ON DELETE CASCADE,
    tmdb_id INTEGER NOT NULL,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    original_title TEXT NOT NULL,
    year INTEGER,
    poster TEXT,
    overview TEXT,
    genres TEXT,
    runtime INTEGER,
    tmdb_rating REAL,
    tmdb_votes INTEGER,
    imdb REAL,
    offers TEXT NOT NULL CHECK (json_valid(offers)),
    PRIMARY KEY (round_id, tmdb_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE round_votes (
    round_id INTEGER NOT NULL,
    tmdb_id INTEGER NOT NULL,
    person_id INTEGER NOT NULL REFERENCES round_people(id) ON DELETE CASCADE,
    yes INTEGER NOT NULL CHECK (yes IN (0, 1)),
    PRIMARY KEY (person_id, tmdb_id),
    FOREIGN KEY (round_id, tmdb_id) REFERENCES round_films(round_id, tmdb_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;
CREATE INDEX round_votes_film ON round_votes (round_id, tmdb_id);

-- Was ein Nutzer beim Wischen mit anderen entschieden hat, für spätere Runden. Allein zählt die Stimmung, da bleibt nichts. Name und Plakat stehen in list_titles.
-- genres sind Namen wie in titles und gelten fünf Monate, danach werden sie geleert.
CREATE TABLE decisions (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    tmdb_id INTEGER NOT NULL,
    yes INTEGER NOT NULL CHECK (yes IN (0, 1)),
    genres TEXT,
    decided_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (user_id, kind, tmdb_id)
) STRICT, WITHOUT ROWID;
