-- Anmeldung bei Jellyfin je Nutzer. Das Passwort wird nie gespeichert, token verlässt den Server nur Richtung Jellyfin.
-- Ohne token ist die Anmeldung dort abgelaufen und muss erneuert werden.
CREATE TABLE jellyfin_accounts (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    account_id TEXT NOT NULL,
    name TEXT NOT NULL,
    device TEXT NOT NULL,
    token TEXT,
    library_at TEXT
) STRICT;

-- Filme und Serien, die dieses Konto dort sehen darf, höchstens einmal am Tag ersetzt.
CREATE TABLE jellyfin_titles (
    user_id INTEGER NOT NULL REFERENCES jellyfin_accounts(user_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('film', 'serie')),
    tmdb_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, kind, tmdb_id)
) STRICT, WITHOUT ROWID;
