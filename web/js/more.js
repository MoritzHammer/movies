import { html, render } from '/kit/js/dom.js';
import { themeName } from './appearance.js';
import { usualYear } from './year-list.js';

const row = (href, name, text, value = '') => html`
  <li><a class="list-row more-row" href="${href}"><span class="grow film-main"><span class="list-row-title">${name}</span><span class="meta-label">${text}</span></span>
    ${value ? html`<span class="meta-label">${value}</span>` : ''}<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M9 5l7 7-7 7"/></svg></a></li>`;

export function moreView({ root }) {
  render(root, html`
    <div class="page-head"><h1 class="section-title">Mehr</h1></div>
    <div class="stack stack--loose">
      <section class="stack stack--tight"><h2 class="shelf-title">Ansehen</h2><ul class="list">
        ${row('#/statistik', 'Statistik', 'Lieblingstitel, Top 10, Tierlist, Bewertungen und Jahresrückblick')}
        ${row('#/jahr', `Watchlist ${usualYear()}`, 'Was du in dem Jahr sehen willst und was davon schon geschafft ist')}
        ${row('#/gruppen', 'Gruppen', 'Watchlists zusammenlegen und sehen, was ihr alle wollt')}
        ${row('#/neu', 'Neu für dich', 'Einladungen, neue Staffeln und Vorschläge aus Jellyfin')}
        ${row('#/starts', 'Kommende Starts', 'Filme deiner Watchlist und neue Staffeln, auf Wunsch mit Nachricht')}
        ${row('#/aufraeumen', 'Aufräumen', 'Gesehenes ohne Sterne bewerten, vormerken oder entfernen')}
      </ul></section>
      <section class="stack stack--tight"><h2 class="shelf-title">Einstellen</h2><ul class="list">
        ${row('#/dienste', 'Meine Dienste', 'Deine Abos und Jellyfin für die Watchlist')}
        ${row('#/darstellung', 'Darstellung', 'Tag, Nacht, Bunt und Hintergrund', themeName())}
        ${row('#/import', 'Import und Export', 'IMDb und Letterboxd übernehmen, alles als CSV sichern')}
      </ul></section>
      <section class="stack stack--tight"><h2 class="shelf-title">Datenquelle</h2>
        <p class="body-copy">Filmdaten, Plakate und Durchschnittswerte kommen von <a class="text-link" href="https://www.themoviedb.org" target="_blank" rel="noopener">TMDB</a>.</p>
        <p class="body-copy">Wo ein Titel läuft, stammt von <a class="text-link" href="https://www.justwatch.com/de" target="_blank" rel="noopener">JustWatch</a>.</p>
        <p class="body-copy">Bewertungen von IMDb und Rotten Tomatoes kommen über OMDb (omdbapi.com), Lizenz CC BY-NC 4.0.</p>
        <img class="tmdb-logo" src="/icons/tmdb.svg" alt="The Movie Database (TMDB)">
        <p class="hint" lang="en">This product uses the TMDB API but is not endorsed or certified by TMDB.</p>
      </section>
    </div>`);
}
