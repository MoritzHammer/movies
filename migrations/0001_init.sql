-- Migrationen nur ergänzen, nie ändern. Die Tabelle users legt das Kit an.
CREATE TABLE entries (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    rating INTEGER CHECK (rating BETWEEN 1 AND 10),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    deleted_at TEXT
) STRICT;
CREATE INDEX entries_user ON entries (user_id, created_at);
