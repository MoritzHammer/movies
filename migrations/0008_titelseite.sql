-- Für die Seite eines Titels: Szenenbild, Handlung, Genres und die Kennung des Trailers bei YouTube.
ALTER TABLE titles ADD COLUMN backdrop TEXT;
ALTER TABLE titles ADD COLUMN overview TEXT;
ALTER TABLE titles ADD COLUMN genres TEXT;
ALTER TABLE titles ADD COLUMN trailer TEXT;
-- Vorhandene Titel beim nächsten Auffrischen neu holen, damit die Angaben dazukommen.
UPDATE titles SET tmdb_votes = NULL;
