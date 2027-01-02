-- „Zusammen geschaut“: Wer einen Stand oder eine Sichtung einträgt, bietet sie anderen an. Beim anderen ändert das nichts,
-- bis er selbst zustimmt. Mit viewing_id gilt es der Sichtung, sonst dem Stand in season, episode und minute.
CREATE TABLE together (
    id INTEGER PRIMARY KEY,
    from_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    to_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    viewing_id INTEGER REFERENCES viewings(id) ON DELETE CASCADE,
    season INTEGER CHECK (season BETWEEN 1 AND 999),
    episode INTEGER CHECK (episode BETWEEN 1 AND 9999),
    minute INTEGER CHECK (minute BETWEEN 1 AND 999),
    -- Letzte Sichtung überhaupt, als der Stand angeboten wurde. Spätere machen ihn hinfällig.
    at_viewing INTEGER,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    -- Abgelehnt oder durch einen eigenen Stand erledigt.
    answered_at TEXT,
    CHECK (from_id <> to_id)
) STRICT;
-- Vom Stand gilt nur der neueste, Sichtungen stehen einzeln.
CREATE UNIQUE INDEX together_position ON together (from_id, to_id, title_id) WHERE viewing_id IS NULL;
CREATE UNIQUE INDEX together_viewing ON together (viewing_id, to_id) WHERE viewing_id IS NOT NULL;
CREATE INDEX together_to ON together (to_id, title_id);

-- Mit wem man einen Titel zuletzt geschaut hat, als Vorauswahl fürs nächste Mal.
CREATE TABLE watched_with (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    friend_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, title_id, friend_id)
) STRICT, WITHOUT ROWID;

-- Wem user_id etwas anbieten darf: Freunden und allen, die in derselben Gruppe mitmachen.
CREATE VIEW companions AS
    SELECT user_id, friend_id FROM friends
    UNION
    SELECT a.user_id, b.user_id FROM group_members a
    JOIN groups g ON g.id = a.group_id AND g.deleted_at IS NULL
    JOIN group_members b ON b.group_id = a.group_id AND b.user_id <> a.user_id AND b.joined_at IS NOT NULL AND b.left_at IS NULL
    WHERE a.joined_at IS NOT NULL AND a.left_at IS NULL;
