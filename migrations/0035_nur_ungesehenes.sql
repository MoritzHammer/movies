-- „Nur Ungesehenes“ beim Filmsucher: 1 lässt weg, was einer der Mitwirkenden schon gesehen hat.
ALTER TABLE rounds ADD COLUMN unseen INTEGER NOT NULL DEFAULT 1 CHECK (unseen IN (0, 1));
