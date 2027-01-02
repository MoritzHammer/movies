# AGENTS.md: Movies

Vor jeder Änderung `kit/RULES.md` lesen. Dort stehen die festen Werte und die Regeln.

## Aufbau

- `kit/` und `web/kit/`: Kopie des Bauhaus-Kits. **Nie hier ändern**, sondern im Kit und dann neu einspielen.
- `src/`: ein Modul je Bereich mit Routen, Abfragen und Tests. Vorbild: `src/diary.rs`.
- `src/tmdb.rs`, `src/tmdb/`: einziger Weg zur TMDB-API. Der Schlüssel darf nie in Log, Antwort oder Repo landen.
- `src/jellyseerr.rs`: nur ein Link aus `JELLYSEERR_URL`, kein Zugriff auf Jellyseerr.
- `src/jellyfin/`, `web/js/jellyfin.js`: Jellyfin mit dem eigenen Konto. `client` ist der einzige Weg dorthin, nur lesend. Der Server gehört jemand anderem: selten fragen, und nur, wenn der Nutzer gerade da ist. Passwort nie speichern; Token nie in Log, Antwort oder Repo.
- `src/letterboxd/`: liest stündlich den öffentlichen Feed (`feed`) und übernimmt Neues ins Tagebuch. `people` liest dieselben Feeds von Leuten, denen der Nutzer dort folgt, für „Entdecken“; die Namen trägt er selbst ein (`web/js/letterboxd-people.js`), gespeichert ist nur, was gerade im Feed steht. Sonst wird bei Letterboxd nichts gelesen. `letterboxd_entries` hält fest, welcher Eintrag dort zu welcher Sichtung hier gehört, damit nichts doppelt oder nach dem Löschen wiederkommt.
- `src/omdb.rs`: einziger Weg zu OMDb, für IMDb und Rotten Tomatoes. Für den Schlüssel gilt dasselbe wie bei TMDB. Lädt erst beim Öffnen einer Titelseite, ohne Schlüssel oder Antwort fehlen die Werte einfach.
- `src/sagas.rs`: Filmreihen. `titles.saga_id` nennt die Reihe (leer heißt noch nicht gefragt, 0 keine), `sagas` und `saga_films` gehören allen und werden wöchentlich aufgefrischt. Neu ist ein Teil, der nach der ersten eigenen Sichtung aus der Reihe erschienen ist.
- `src/news.rs`: „Neu für dich“, neue Staffeln, neue Teile von Filmreihen und Vorschläge aus Jellyfin. Staffeln und Filme stehen auch als Kachel bei „Entdecken“. Wird berechnet, gespeichert ist nur Ausgeblendetes (`dismissals`).
- `src/groups.rs`, `web/js/groups.js`: Gruppen mit gemeinsamer Watchlist, von Moritz gewünscht wie der Lesekreis der Bibliothek. Es gibt keine zweite Liste: Die Gruppe zeigt die `watchlist` aller, die zugesagt haben (`group_members.joined_at`, ohne `left_at`). Geteilt wird nur Vorgemerktes, nie Angefangenes, Gesehenes, Sterne, Notizen oder selbst eingetragene Titel. Nur hier, bei „Freunde“, bei „Zusammen geschaut“ und bei „Finde Film“ sieht ein Nutzer Daten eines anderen.
- `src/friends.rs`, `web/js/friends.js`: „Freunde“, von Moritz gewünscht wie der Lesekreis der Bibliothek. Nach der Zusage (`friendships.accepted_at`) sehen beide, was der andere gesehen hat, mit Tag und Sternen. Gelesen wird Fremdes nur über die Sicht `friends`. Nie dabei: Notizen, Watchlist, Angefangenes und selbst eingetragene Titel. Eine Gruppe macht niemanden zum Freund.
- `src/rounds/`, `web/js/round.js`, `web/js/round-ui.js`: „Finde Film“ und „Finde Serie“, in einer Gruppe, mit einem Gast oder allein, immer dieselbe Runde (`rounds`). `draw` sucht die Titel aus: Watchlist, früheres Ja, dann TMDB. Frisch Abgelehntes und bei „Nur Ungesehenes“ (`unseen`, anfangs gesetzt) auch Gesehenes fehlt ohne Erklärung. Wer wofür gestimmt hat, steht nie in einer Antwort, und Zahlen erst, wenn man selbst fertig ist. `decisions` merkt Ja und Nein nur bei Runden mit anderen. „Bis zum Match“ (`until_match`) hat kein festes Ende, `settle` prüft nach jeder Stimme, ob es ein Match gibt.
- `src/rounds/guest.rs`, `guest.html`, `web/js/round-guest.js`: derselbe Ablauf ohne Anmeldung unter `/ext/film/{token}`. Der Proxy lässt dort nur `/ext` und `/kit` durch, deshalb lädt `round-ui.js` aus `web/js/` nur `swipe.js` (das Wischen, auch fürs Nachtragen), und neue Dateien für den Gast gehören in `file` in `guest.rs`. „Gesehen“ (`votes.rs`, nicht für den Gast) ist für alle anderen ein Nein und trägt den Titel ohne Datum ins eigene Tagebuch ein; „Einen zurück“ nimmt beides zurück.
- `src/streaming.rs`, `web/js/streaming.js`: „Meine Dienste“ und was von der Watchlist dort läuft. `title_offers` gehört allen, `services` dem Nutzer. Die Fassung mit Werbung zählt als derselbe Dienst (`plain_name`). Was ein Titel wo kostet (`Cost`), steht nur auf seiner Seite (`web/js/providers.js`), ohne Preise, denn TMDB liefert keine. „Abo“ oder „Gratis“ in der Auswahl kommt aus einer kurzen Liste bekannter Dienste in `streaming.js`, danach richtet sich auch der eigene Abschnitt „Gratis“.
- `web/js/welcome.js`: fragt jeden beim allerersten Öffnen nach seinen Diensten, von Moritz als Pflicht gewünscht, deshalb ohne Schließen und nicht über die Einrichtung des Kits. Beantwortet heißt `setup: fertig` in `/api/me/progress`. In den Browser-Tests beantwortet `welcome-done.mjs` die Frage vorab.
- `src/shares.rs`, `web/js/shelves.js`: Regale als öffentliche Seite teilen. Links, Seite und Oberfläche kommen aus dem Kit, hier steht nur die Auswahl (`what`, z. B. `jahr/2026`) und was nach außen geht: nie Notizen oder Tage. Ohne Anmeldung erreichbar ist nur `/ext`. `src/poster_tones.rs`: Farbe je Plakat, einmal bestimmt (Migration 0027).
- `src/legal.json`: Impressum und Datenschutz unter `/ext`. Jede neue Tabelle mit Persönlichem, jeder neue Dienst und alles, was der Browser speichert, gehört dort hinein, und zwar so, wie es wirklich ist. `kit/check.mjs` und `legalTests` prüfen das. Name und Anschrift stehen nur in der `.env` (`LEGAL_…`), nie im Repo.
- `src/upcoming.rs`, `web/js/upcoming.js`: Kommende Starts aus `title_dates` (Filme) und `title_seasons` (Serien), dazu die Nachricht am Starttag. `src/ntfy.rs` ist der einzige Weg zu ntfy.
- `src/titles.rs`: Daten zu Filmen und Serien, gemeinsam für alle Nutzer. Eindeutig sind erst Art (`film`, `serie`) und TMDB-Nummer zusammen.
- Alles Persönliche steht in `viewings` (eine Zeile je Sichtung, `season` leer heißt Film oder ganze Serie), `watchlist` (mit `started_at` heißt „Schaue ich gerade“, `state` macht daraus „Pausiert“ oder „Abgebrochen“), `poster_choices`, `favorites` und `dismissals`. Wer ein Plakat ausgibt, nimmt `COALESCE(p.path, t.poster)`.
- `src/position.rs`, `web/js/position.js`: Stand bei Angefangenem, bei Serien Staffel, Folge und Minute, bei Filmen die Minute. Ein Merkzettel in `watchlist` (`at_*`), keine Folgenliste und kein Eintrag im Tagebuch. Gelesen wird er nur über die Sicht `positions`, sie lässt Überholtes weg. Beim Eintragen einer Serie führt „Nur bis zu einer Folge“ (`openViewing` in `film.js`) zum selben Stand.
- `src/together.rs`, `web/js/together.js`: „Zusammen geschaut mit“ beim Merken eines Stands und beim Eintragen. Anbieten darf man es nur Freunden und Mitgliedern gemeinsamer Gruppen (Sicht `companions`), und beim anderen ändert sich erst etwas, wenn er es selbst übernimmt. Ob ein Angebot noch offen ist, rechnet `offers` aus seinem Stand und Tagebuch, gespeichert ist nur die Antwort (`answered_at`). Nie dabei: Sterne, Notiz und selbst eingetragene Titel.
- `src/priority.rs`, `web/js/priority.js`: Priorität von 1 bis 10 wie in der Bibliothek. Bei Vorgemerktem steht sie in `watchlist.priority`, bei Gesehenem heißt sie „Wieder schauen“ und steht in `rewatch`. Was dort noch gilt, sagt die Sicht `rewatches`: nur bis zur nächsten Sichtung. Angefangenes hat keine. Gruppen sehen sie nicht.
- `src/year_list.rs`, `web/js/year-list.js`, `web/js/plan.js`: Watchlist für ein Jahr nach dem Vorbild der Leseliste in der Bibliothek. Erledigt ergibt sich aus dem Tagebuch. Neues kommt auch auf die `watchlist`, danach sind beide unabhängig. Gruppen sehen sie nicht.
- `src/import/`: Datei lesen (`parse`), Titel zuordnen (`lookup`), Änderungen planen (`plan`). Vorschau und Übernahme nutzen denselben Plan. Jede Letterboxd-CSV geht auch einzeln, und in jeder Reihenfolge muss dasselbe herauskommen. Letterboxd führt auch Miniserien; steht ihr ein gleichnamiger Film aus dem Jahr gegenüber, wird gefragt. `viewings.source` ist leer bei allem, was von Hand kommt oder geändert wurde, das rührt kein Import an.
- `src/favorites.rs`, `web/js/favorites.js`: je vier Lieblingsfilme und Lieblingsserien. Gespeichert wird immer die ganze Reihe einer Art. `web/js/favorites-share.js` macht daraus ein Bild zum Teilen.
- `src/tierlist.rs`, `web/js/tierlist.js`: Film-Tierlist nach dem Vorbild der Bibliothek, je Jahr (0 heißt alle). Gespeichert sind nur Namen und Reihenfolge, die Filme kommen aus dem Tagebuch. Ohne eigene Reihenfolge gelten die Sterne, Verschieben ändert sie nie. `web/js/tierlist-share.js` macht daraus ein Bild.
- `src/top_ten.rs`, `web/js/top-ten.js`, `web/js/top-ten-share.js`: Top 10 des Jahres, Filme und Serien getrennt, selbst gewählt. Es zählt das Jahr der Sichtung. Ein Platz gilt nur, solange der Titel in dem Jahr im Tagebuch steht.
- `web/js/stats.js`: Statistik, rechnet im Browser aus Tagebuch und Watchlist und geht deshalb offline.
- `web/js/review.js`: Jahresrückblick als Bild. Gemeinsames mit „Teilen“ (Plakat, Sterne, Teilen-Menü) steht in `web/js/canvas.js`.
- `web/js/rated.js`: eigene Bewertungen nach Sternen und die Auswahl von Art und Jahr. Verteilung, Schnitt und Seite zählen gleich: jeder Titel und jede Staffel einmal, mit den neuesten Sternen.
- `web/app.css`, `web/js/`: Eigenes dieser App. Eine Datei je Ansicht. Startseite ist die Sammlung (`collection.js`): jeder Titel einmal, im Browser aus Tagebuch und Watchlist zusammengesetzt, damit sie offline geht.
- `web/js/log-letterboxd.js`: „In Letterboxd eintragen“ für Filme. Auf iPhone und iPad ein Link in die App mit Titel, Tag und Sternen, sonst die Filmseite. Nie mit Notiz.
- `web/js/settings.js`: Einstellungen nach dem Kit. Import, Export, Letterboxd, Dienste und Jellyfin sind Blöcke daraus und stehen in ihren eigenen Dateien. `web/js/more.js` ergänzt „Mehr“ aus dem Kit um die Datenquellen, TMDB verlangt sie.
- `web/js/status.js`: Sterne und Status eines Titels, einmal für seine Seite und fürs Plakat unter der Maus. Sterne gelten der neuesten Sichtung. Priorität, Jahr und Stand stecken unter „Planen“.
- `src/people.rs`, `web/js/person.js`, `web/js/taste.js`: Besetzung und Regie, die Seite einer Person (auch mit Filmen, die man nirgends gespeichert hat, frisch von TMDB) und die häufigsten Namen, Genres und Länder. `people` und `title_people` gehören allen. `titles.credits = 0` heißt: noch nicht geholt, das Auffrischen holt es nach.
- `src/catchup.rs`, `web/js/catchup.js`, `web/js/catchup-swipe.js`: „Nachtragen“, bekannte Titel zum Antippen oder Wischen, mit Jahr, mit „vor 2026“ oder ganz ohne Datum. Beim Wischen merkt sich `not_seen` das „Nein“, damit es dort nicht wiederkommt; „Bis Staffel 3“ legt je Staffel einen Eintrag an. Solche Einträge haben `viewings.vague` und für „vor“ dazu `before_year` (Migrationen 0034 und 0036). Nach außen geht `watched` („2024-05-01“, „2024“, „-2026“ für „vor 2026“ oder leer), sortiert wird nach `watched_on`, das immer ein ganzes, dann aber erfundenes Datum ist: nie ausgeben. Was damals schon erschienen war, fragt man mit `seen_by`. Im Browser schreiben `dayText` und `seenText` aus `film.js` den Tag.
- `web/js/tidy.js`: „Aufräumen“, Gesehenes ohne Sterne nacheinander. Vormerken und Entfernen laufen über `mine/tidy` in `src/corrections.rs` und betreffen nur die Sichtungen dieses Films, dieser ganzen Serie oder dieser Staffel.
- `src/discover.rs`, `src/discover/lists/`, `web/js/discover.js`: „Entdecken“ nach dem Vorbild der Bibliothek. Die Bestenlisten liegen als Dateien im Repo, mit den Nummern von TMDB aus Wikidata; Namen und Plakate dazu stehen in `list_titles`. Der Jahresfilter (`web/js/years.js`) gilt für alle Listen; feste filtert der Server, die von TMDB fragt er über `/discover` ab. Gezogen wird nur, was der Nutzer weder gesehen noch vorgemerkt hat.
- `web/js/tonight.js`: „Was schauen wir heute?“, drei Titel von der Watchlist nach Zeit und Lust. Rechnet im Browser. Was wo läuft, holt `loadShelf` in `streaming.js`, auch für „Aus deinem Regal“.
- Navigation wie in der Bibliothek: „Freunde“ und die Statistik stehen am Rechner in der Kopfzeile und am Handy unter „Mehr“, denn unten ist nur Platz für fünf Ziele.
- `web/js/quick.js`: Schnellmenü bei langem Drücken oder Rechtsklick auf jedes Plakat, auch in Dialogen und auf Knöpfen. Das Plakat bringt dafür `data-quick` aus `poster()` mit, neue Ansichten müssen nichts tun. Ausgenommen sind Dialoge, die schon diesem Titel gelten (`quick: false`). Nur eine Abkürzung, nichts darf allein dort stehen.
- `web/js/back.js`: Zurück-Link über allen Unterseiten. Neue Seiten dort mit Name und Ebene eintragen.
- Eigene Flächen bekommen am Ende von `web/app.css` ihren Ton für Bunt.
- `migrations/`: nur ergänzen, nie ändern.

## Arbeitsweise

- **Fehler beheben:** Zuerst mit einem Test nachstellen, der deswegen fehlschlägt. Erst dann ändern, bis er besteht. Der Test bleibt. Lässt sich der Fehler nicht im Test nachstellen, das mit Grund dazuschreiben.
- **Ursache vor Korrektur:** Erst belegen, woher der Fehler kommt (Meldung, Log, kleinster Fall), dann dort ändern, nicht am Symptom. Hilft eine Korrektur nicht, sie zurücknehmen, statt die nächste daraufzusetzen.
- **Fertig heißt geprüft:** „Fertig“ oder „behoben“ nur, wenn die Prüfungen unten seit der letzten Änderung gelaufen sind. Was nicht geprüft wurde, ausdrücklich nennen.

## Prüfen, vor jedem Commit

```bash
node kit/check.mjs
cargo test
(cd tests/e2e && npm ci && npm test)
```

Die Browser-Tests messen auch die Startzeit (`startTests`). Über der Grenze: erst die Ursache suchen, eine weitere Grenze nur mit Grund hier in der Datei. Der erste Start darf 100 statt 80 Anfragen brauchen, weil die App mehr Dateien hat als die Vorlage. In der CI prüft zusätzlich cargo-deny die Abhängigkeiten und zizmor die GitHub-Abläufe.

Lokal starten, ohne Schlüssel und mit nachgebautem TMDB, Jellyfin, Letterboxd, OMDb und ntfy:

```bash
node tests/e2e/fake-tmdb.mjs 4191 &
node tests/e2e/fake-jellyfin.mjs 4192 &
node tests/e2e/fake-letterboxd.mjs 4193 &
node tests/e2e/fake-omdb.mjs 4194 &
node tests/e2e/fake-ntfy.mjs 4195 &
TMDB_API_URL=http://127.0.0.1:4191 TMDB_IMAGE_URL=http://127.0.0.1:4191 TMDB_API_KEY=test JELLYFIN_URL=http://127.0.0.1:4192 LETTERBOXD_URL=http://127.0.0.1:4193 OMDB_API_URL=http://127.0.0.1:4194 OMDB_API_KEY=test NTFY_URL=http://127.0.0.1:4195 AUTH_MODE=none DATA_DIR=./data cargo run   # http://127.0.0.1:8080
```

## Neue Ansicht

1. Route in `web/js/app.js`, eigene Datei für die Ansicht, Unterseiten auch in `web/js/back.js`.
2. Adresse unter `VIEWS` in `tests/e2e/app.spec.mjs` eintragen.
3. Neuer Bereich am Server: Pflichttest mit zwei Nutzern wie in `src/diary.rs`.
4. Sollen Daten offline lesbar sein, den Pfad in `web/sw.js` unter `apiCache` eintragen.
