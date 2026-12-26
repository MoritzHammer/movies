-- Was ein Nutzer aus seiner Sammlung entfernt oder einem anderen Titel zugeordnet hat. Import, Letterboxd-Feed
-- und Jellyfin halten sich daran, solange ihr Eintrag nicht neuer ist als day. to_title_id NULL heißt: entfernt.
CREATE TABLE corrections (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id INTEGER NOT NULL REFERENCES titles(id),
    to_title_id INTEGER REFERENCES titles(id),
    day TEXT NOT NULL,
    -- Stand davor als JSON, für „Rückgängig“.
    before TEXT NOT NULL,
    PRIMARY KEY (user_id, title_id),
    CHECK (to_title_id IS NULL OR to_title_id <> title_id)
) STRICT;
