import { html, render } from '/kit/js/dom.js';
import { syncThemeButtons } from '/kit/js/theme.js';

export function moreView({ root }) {
  render(root, html`
    <div class="page-head"><h1 class="section-title">Mehr</h1></div>
    <div class="stack"><section class="panel stack" aria-labelledby="news-title">
      <h2 class="panel-title" id="news-title">Neu für dich</h2>
      <p class="body-copy">Neue Staffeln und Vorschläge aus Jellyfin.</p>
      <div><a class="btn" href="#/neu">Ansehen</a></div>
    </section>
    <section class="panel stack" aria-labelledby="starts-title">
      <h2 class="panel-title" id="starts-title">Kommende Starts</h2>
      <p class="body-copy">Wann Filme deiner Watchlist und neue Staffeln starten, auf Wunsch mit Nachricht.</p>
      <div><a class="btn" href="#/starts">Ansehen</a></div>
    </section>
    <section class="panel stack" aria-labelledby="services-title">
      <h2 class="panel-title" id="services-title">Meine Streamingdienste</h2>
      <p class="body-copy">Wähle deine Abos und verbinde Jellyfin, dann zeigt die Watchlist, was dort läuft.</p>
      <div><a class="btn" href="#/dienste">Dienste wählen</a></div>
    </section>
    <section class="panel stack" aria-labelledby="theme-title">
      <h2 class="panel-title" id="theme-title">Darstellung</h2>
      <div class="seg-group" role="group" aria-labelledby="theme-title">
        <button type="button" data-theme="day">Tag</button>
        <button type="button" data-theme="night">Nacht</button>
        <button type="button" data-theme="system">System</button>
      </div>
    </section>
    <section class="panel stack" aria-labelledby="data-title">
      <h2 class="panel-title" id="data-title">Deine Daten</h2>
      <p class="body-copy">Bewertungen aus IMDb und Letterboxd übernehmen oder alles als CSV sichern.</p>
      <div><a class="btn" href="#/import">Import und Export</a></div>
    </section>
    <section class="panel stack" aria-labelledby="source-title">
      <h2 class="panel-title" id="source-title">Datenquelle</h2>
      <p class="body-copy">Filmdaten, Plakate und Durchschnittswerte kommen von <a class="text-link" href="https://www.themoviedb.org" target="_blank" rel="noopener">TMDB</a>.</p>
      <p class="body-copy">Wo ein Titel läuft, stammt von <a class="text-link" href="https://www.justwatch.com/de" target="_blank" rel="noopener">JustWatch</a>.</p>
      <p class="body-copy">Bewertungen von IMDb und Rotten Tomatoes kommen über OMDb (omdbapi.com), Lizenz CC BY-NC 4.0.</p>
      <img class="tmdb-logo" src="/icons/tmdb.svg" alt="The Movie Database (TMDB)">
      <p class="hint" lang="en">This product uses the TMDB API but is not endorsed or certified by TMDB.</p>
    </section></div>`);
  syncThemeButtons();
}
