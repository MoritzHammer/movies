-- Selbst Eingetragenes, das es bei TMDB nicht gibt. Es gehört einem Nutzer und trägt eine Nummer unter null.
ALTER TABLE titles ADD COLUMN owner_id INTEGER REFERENCES users(id) ON DELETE CASCADE CHECK ((owner_id IS NULL) = (tmdb_id >= 0));
CREATE INDEX titles_owner ON titles (owner_id);
