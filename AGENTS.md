# AGENTS.md: Movies

Vor jeder Änderung `kit/RULES.md` lesen. Dort stehen die festen Werte und die Regeln.

## Aufbau

- `kit/` und `web/kit/`: Kopie des Bauhaus-Kits. **Nie hier ändern**, sondern im Kit und dann neu einspielen.
- `src/`: ein Modul je Bereich mit Routen, Abfragen und Tests. Vorbild: `src/diary.rs`.
- `src/tmdb.rs`: einziger Weg zur TMDB-API. Der Schlüssel darf nie in Log, Antwort oder Repo landen.
- `src/jellyseerr.rs`: nur ein Link aus `JELLYSEERR_URL`, kein Zugriff auf Jellyseerr.
- `src/titles.rs`: Daten zu Filmen und Serien, gemeinsam für alle Nutzer. Eindeutig sind erst Art (`film`, `serie`) und TMDB-Nummer zusammen.
- Alles Persönliche steht in `viewings` (eine Zeile je Sichtung, `season` leer heißt Film oder ganze Serie), `watchlist` und `poster_choices`. Wer ein Plakat ausgibt, nimmt `COALESCE(p.path, t.poster)`.
- `src/import/`: Datei lesen (`parse`), Titel zuordnen (`lookup`), Änderungen planen (`plan`). Vorschau und Übernahme nutzen denselben Plan. `viewings.source` ist leer bei allem, was von Hand kommt oder geändert wurde, das rührt kein Import an.
- `web/app.css`, `web/js/`: Eigenes dieser App. Eine Datei je Ansicht.
- `migrations/`: nur ergänzen, nie ändern.

## Prüfen, vor jedem Commit

```bash
node kit/check.mjs
cargo test
(cd tests/e2e && npm ci && npm test)
```

Lokal starten, ohne Schlüssel und mit nachgebautem TMDB:

```bash
node tests/e2e/fake-tmdb.mjs 4191 &
TMDB_API_URL=http://127.0.0.1:4191 TMDB_IMAGE_URL=http://127.0.0.1:4191 TMDB_API_KEY=test AUTH_MODE=none DATA_DIR=./data cargo run   # http://127.0.0.1:8080
```

## Neue Ansicht

1. Route in `web/js/app.js`, eigene Datei für die Ansicht.
2. Adresse in `designTests([...])` in `tests/e2e/app.spec.mjs` eintragen.
3. Neuer Bereich am Server: Pflichttest mit zwei Nutzern wie in `src/diary.rs`.
4. Sollen Daten offline lesbar sein, den Pfad in `web/sw.js` unter `apiCache` eintragen.
