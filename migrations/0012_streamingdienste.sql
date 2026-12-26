-- Streamingdienste, die ein Nutzer hat. provider_id ist die Nummer bei TMDB.
CREATE TABLE services (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, provider_id)
) STRICT;

-- Wo ein Titel in Deutschland im Abo oder kostenlos läuft, gemeinsam für alle Nutzer. Nur für Titel auf einer Watchlist.
CREATE TABLE title_offers (
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    provider_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    logo TEXT,
    PRIMARY KEY (title_id, provider_id)
) STRICT;
-- Wann zuletzt nachgesehen wurde. NULL heißt: noch nie.
ALTER TABLE titles ADD COLUMN offers_at TEXT;
