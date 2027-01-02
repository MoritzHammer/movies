# Movies

Filme und Serien loggen, bewerten und vormerken. Selbst gehostete App auf Basis des Bauhaus-Kits: Rust, SQLite und Vanilla-JS in einem Programm.

```bash
TMDB_API_KEY=… AUTH_MODE=none DATA_DIR=./data cargo run   # http://127.0.0.1:8080
```

Auf dem Server: `.env.example` nach `.env` kopieren, anpassen, `TMDB_API_KEY` eintragen, `docker compose up -d`. Die App liegt dann auf Port 8100, änderbar über `PORT` in der `.env`. Der Reverse Proxy leitet mit Authelia weiter und muss `Remote-User` selbst setzen. Für `/api/` sollte er bei abgelaufener Sitzung 401 antworten statt umzuleiten.

Eine fertige Vorlage für den Nginx Proxy Manager steht in `deploy/nginx-authelia.conf`. Wichtig ist die Ausnahme für `/icons/` und `/manifest.webmanifest`: Das Handy holt beides ohne Anmeldung, sonst fehlt das Icon auf dem Startbildschirm.

Im Nginx Proxy Manager „Cache Assets“ am besten auslassen, sonst bleiben Icons nach einem Update bis zu einem Tag alt. Bis Version 0.2.0 passten dann auch Styles und Skripte nicht zur neuen Seite. Liegt Cloudflare davor, stell dort „Browser Cache TTL“ auf „Respect Existing Headers“.

In den Einstellungen unter „Werkzeuge“ lassen sich Bewertungen und Watchlist von IMDb (CSV) und Letterboxd (ZIP oder einzelne CSVs, auch mehrere auf einmal) importieren und alle Daten als CSV sichern.

Wer dort seinen Letterboxd-Namen einträgt, bekommt neue Einträge aus seinem öffentlichen Letterboxd-Tagebuch stündlich übernommen. Der Feed enthält nur die letzten rund zehn, ältere holt der Import. Eigene Einträge in Movies bleiben, wie sie sind. Der Server muss dafür `letterboxd.com` erreichen.

Unter „Leute bei Letterboxd“ trägst du ein, wem du dort folgst. Ihre letzten Bewertungen stehen dann bei „Entdecken“, gelesen stündlich aus ihren öffentlichen Feeds. Die Liste der Gefolgten gibt Letterboxd nicht heraus, deshalb trägst du die Namen einmal selbst ein.

Steht `JELLYSEERR_URL` in der `.env`, führt auf jeder Film- und Serienseite ein Knopf zum selben Titel in Jellyseerr. Die Anfrage schickst du dort ab, ein Schlüssel ist nicht nötig.

Mit `JELLYFIN_URL` in der `.env` meldet sich jeder in den Einstellungen unter „Meine Dienste“ mit seinem eigenen Jellyfin-Konto an. Auf der Watchlist steht dann, was es dort gibt, und fertig Geschautes erscheint als Vorschlag über der Sammlung. Die App liest nur und fragt selten: den Bestand höchstens einmal am Tag, Geschautes höchstens einmal je Stunde. Das Passwort wird nicht gespeichert, nur die Anmeldung (Token) in der Datenbank, also auch in deren Sicherungen. Filme und Serien brauchen in Jellyfin eine TMDB-Nummer. `JELLYFIN_API_KEY` und `JELLYFIN_USERS` gibt es seit 0.4.0 nicht mehr.

Mit `OMDB_API_KEY` in der `.env` stehen auf jeder Titelseite auch die Bewertungen von IMDb und Rotten Tomatoes. Den kostenlosen Schlüssel gibt es auf [omdbapi.com](https://www.omdbapi.com/apikey.aspx), er reicht für 1.000 Anfragen am Tag und nur für private Nutzung. Der Server fragt je Titel höchstens einmal täglich, erst beim Öffnen der Seite. Für Serien fehlt der Wert von Rotten Tomatoes oft.

Beim ersten Öffnen fragt Movies jeden Nutzer, welche Streamingdienste er hat, und IPTV, wenn es eingerichtet ist. Ändern lässt sich das in den Einstellungen unter „Meine Dienste“. Die Watchlist zeigt dann auf Wunsch nur, was dort im Abo oder kostenlos läuft. Der Server sieht dafür je vorgemerktem Titel einmal am Tag nach.

„Kommende Starts“ zeigt, wann Filme der Watchlist in Deutschland ins Kino kommen oder digital erscheinen und wann neue Staffeln starten. Mit `NTFY_URL` (und `NTFY_TOKEN`) in der `.env` kommt am Starttag ab 9 Uhr eine Nachricht. Das Thema trägt jeder dort selbst ein.

Mit `XTREAM_URL`, `XTREAM_USERNAME` und `XTREAM_PASSWORD` in der `.env` gleicht Movies deine Watchlist mit den Filmen und Serien deines IPTV-Anbieters ab. Wähle dafür in den Einstellungen unter „Meine Dienste“ den Eintrag „IPTV“. Der Server holt einmal am Tag nur die Titellisten, nie einen Stream, und legt nur Namen, Jahr und TMDB-Nummer ab.

Was TMDB nicht kennt, trägst du über „Selbst eintragen“ unter der Suche ein. Solche Titel sieht nur, wer sie angelegt hat. „Falscher Titel?“ auf der Titelseite hängt alle Einträge an den richtigen Titel um, „Aus meiner Sammlung entfernen“ nimmt sie weg. Import und Letterboxd holen beides nicht zurück.

„Stand merken“ auf der Titelseite, vor dem Anfangen unter „Planen“, hält fest, wo du gerade bist: bei Serien Staffel, Folge und Minute, bei Filmen die Minute. Bei Serien geht das auch gleich beim Eintragen: unter „Was hast du gesehen?“ „Nur bis zu einer Folge“ wählen. Der Stand steht auch auf dem Plakat unter „Läuft“ und verschwindet, sobald du den Film oder die Staffel als gesehen einträgst.

Habt ihr zusammen geschaut, wählst du beim Merken oder Eintragen aus, wer dabei war. Zur Wahl stehen deine Freunde und wer mit dir in einer Gruppe ist. Beim anderen steht dann über der Sammlung, auf der Seite des Titels und unter „Neu für dich“, was du eingetragen hast, und er übernimmt es oder lehnt ab. Von allein ändert sich bei ihm nichts.

„Priorität“ unter „Planen“ auf der Titelseite sagt von 1 bis 10, wie bald du etwas Vorgemerktes sehen willst. Sie steht auf dem Plakat, und die Watchlist beginnt mit der höchsten. Bei Gesehenem heißt das Feld „Wann wieder schauen?“, unter „Gesehen“ zeigt „Wieder schauen“ nur diese Titel. Die Priorität gilt, bis du den Titel anfängst oder (wieder) siehst.

„Watchlist 2027“ unter „Mehr“ und am Rechner über der Watchlist sammelt, was du in einem Jahr sehen willst, und hakt ab, was du dann einträgst. Ein Titel kommt dort oder auf seiner Seite dazu, für dieses und das nächste Jahr. Eine Serie gilt als gesehen, wenn du sie ganz oder ihre neueste Staffel einträgst.

„Top 10 wählen“ in der Statistik hält je Jahr deine zehn besten Filme und Serien fest, aus allem, was du in dem Jahr gesehen hast. Die Liste lässt sich als Bild teilen.

„Aufräumen“ in den Einstellungen unter „Werkzeuge“ geht alles Gesehene ohne Sterne nacheinander durch: bewerten, als ungesehen auf die Watchlist setzen oder entfernen.

„Film-Tierlist“ in der Statistik ordnet die bewerteten Filme eines Jahres oder aller Jahre in fünf Ränge, zuerst nach Sternen. Verschieben, Weglassen und eigene Namen der Ränge ändern die Sterne nicht, und die fertige Liste gibt es als Bild.

„Was schauen wir heute?“ unter „Entdecken“ und im Zufallstipp der Watchlist schlägt drei vorgemerkte Titel vor, die zu eurer Zeit und Lust passen und bei deinen Diensten laufen.

„Entdecken“ zeigt unter „Neu für dich“ neue Staffeln deiner Serien und neue Teile deiner Filmreihen, zieht Überraschungsfilme, auch nach Genre, zeigt Verfügbares von der Watchlist und acht Bestenlisten: Sight and Sound (Kritik und Regie), American Film Institute, BBC Culture (seit 2000 und Weltkino), Oscar, Goldene Palme und die bestbewerteten Filme bei TMDB. Alle lassen sich nach Jahren eingrenzen.

Mit `ADMIN_USER` in der `.env`, deinem Namen bei Authelia, siehst nur du in den Einstellungen „Verwaltung“. Dort lädst du Sicherungen der Datenbank herunter oder legst eine an.

„Regale teilen“ unter „Mehr“ und im Tagebuch macht aus einem Jahr, den Lieblingen, der Watchlist, einer Top 10, einem Genre oder einer Person eine öffentliche Seite voller DVD-Hüllen: Punkte für Sterne, gelber Aufkleber bei fünf Sternen, Staffeln als breite Box, unten „DVD“ oder „SERIE“, jeder Titel anklickbar. Wer den Link hat, sieht deinen Namen, Titel, Regie, Minuten, Sterne und Plakate, nie Notizen oder Tage. Die Seite bleibt aktuell und lässt sich jederzeit zurückziehen. Dasselbe Regal gibt es als Poster zum Drucken: PDF oder Bild, DIN A4 bis A1, Rahmengrößen oder eigene Maße. Dazu kommen ein Bild für Storys (9:16) und ein Zeitraffer als Video. Besucher können Titel empfehlen, das lässt sich pro Link abschalten. Ein zweites Regal, zum Beispiel aus der Bibliothek oder von einem Freund, erscheint auf Wunsch mit auf der Seite, gemischt oder im Vergleich. Den Code für die eigene Webseite gibt es unter „Einbetten“. Dafür braucht der Proxy Ausnahmen für `/ext/` und `/kit/`, siehe `deploy/nginx-authelia.conf`.

„Freunde“ steht am Rechner in der Kopfzeile und am Handy unter „Mehr“. Du fragst jemanden, der Movies auch nutzt, und sobald er zusagt, seht ihr gegenseitig, was ihr gesehen habt, mit Tag und Sternen, auch alles von früher. Daneben stehen deine eigenen Sterne, und was du noch nicht kennst, merkst du mit einem Tipp vor. Notizen, Watchlist und selbst eingetragene Titel bleiben privat. „Nicht mehr teilen“ wirkt sofort und für beide.

„Gruppen“ unter „Freunde“ und am Rechner über der Watchlist legt die Watchlists mehrerer Nutzer zusammen und zeigt, was alle sehen wollen. Geteilt wird erst nach der Zusage und nur Vorgemerktes. Tagebuch, Sterne und Notizen bleiben privat.

Impressum und Datenschutz liegen ohne Anmeldung unter `/ext/impressum` und `/ext/datenschutz` und sind auf jeder geteilten Seite verlinkt. Dafür `LEGAL_NAME`, `LEGAL_ADDRESS`, `LEGAL_EMAIL` und `LEGAL_LOG_DAYS` in der `.env` ausfüllen. Solange etwas fehlt, sagt dir das die App in den Einstellungen unter „Hilfe“.

„Finde Film“ und „Finde Serie“ gibt es unter „Entdecken“ allein, in jeder Gruppe und unter „Gruppen“ mit einem Gast. Jeder wählt Genres und wischt für sich durch dieselben 10 bis 50 Vorschläge, aufhören geht jederzeit. Was einer schon gesehen hat, fehlt, bis du den Haken „Nur Ungesehenes“ wegnimmst. Mit anderen geht statt einer festen Zahl auch „Bis zum Match“: Dann kommen Vorschläge nach, bis alle zu demselben Ja sagen, und die Suche endet für alle. Zuerst kommt, was auf einer Watchlist steht, dann Gutes von TMDB, das bei den Diensten von mindestens einem läuft, auf Wunsch auch zum Leihen und Kaufen. Am Ende steht, was alle wollen, nach Bewertung sortiert. Mit anderen merkt sich die App dein Ja und Nein für spätere Suchen, unter „Gruppen“ kannst du beides zurücknehmen. Ein Gast braucht kein Konto, nur den Link: Er gilt einen Tag und nur für diese Suche, und zu sehen sind dein Name und die Vorschläge mit deinen Diensten. Dafür braucht der Proxy dieselben Ausnahmen für `/ext/` und `/kit/` wie für geteilte Regale.

Suche, Titel und Plakate kommen von TMDB, die Angaben zu Streaminganbietern von JustWatch über TMDB. Mit der TMDB-API spricht nur der Server, die Plakate lädt der Browser direkt von `image.tmdb.org`. Gespeicherte Filmdaten frischt der Server monatlich selbst auf, Serien wöchentlich. Fällt TMDB aus, bleiben Sammlung und Tagebuch lesbar.
