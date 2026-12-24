-- Letterboxd-Name je Nutzer. Dessen öffentlicher Feed wird stündlich gelesen.
CREATE TABLE letterboxd_feeds (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    username TEXT NOT NULL,
    -- Letzter Abgleich, der geklappt hat. problem erklärt, warum es seitdem hakt.
    checked_at TEXT,
    problem TEXT
) STRICT;

-- Welcher Eintrag dort zu welcher Sichtung hier gehört, auch wenn sie von Hand eingetragen, geändert
-- oder gelöscht ist. So kommt nichts doppelt und nichts Gelöschtes zurück.
CREATE TABLE letterboxd_entries (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    entry INTEGER NOT NULL,
    viewing_id INTEGER NOT NULL REFERENCES viewings(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, entry)
) STRICT;
CREATE INDEX letterboxd_entries_viewing ON letterboxd_entries (viewing_id);
