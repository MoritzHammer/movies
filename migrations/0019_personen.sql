-- Besetzung und Regie von TMDB, gemeinsam für alle Nutzer. id ist die Nummer der Person dort.
CREATE TABLE people (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    photo TEXT
) STRICT;

-- idee: von wem eine Serie stammt. position ist die Reihenfolge bei TMDB.
CREATE TABLE title_people (
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    person_id INTEGER NOT NULL REFERENCES people(id),
    role TEXT NOT NULL CHECK (role IN ('regie', 'idee', 'besetzung')),
    position INTEGER NOT NULL,
    character TEXT,
    PRIMARY KEY (title_id, role, person_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX title_people_person ON title_people (person_id);

-- Länder als Kürzel, mit Komma getrennt.
ALTER TABLE titles ADD COLUMN countries TEXT;
-- 0 heißt: Personen und Länder sind noch nie geholt. Das Auffrischen holt sie nach.
ALTER TABLE titles ADD COLUMN credits INTEGER NOT NULL DEFAULT 0;
