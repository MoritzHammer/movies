// „Mehr“ aus dem Kit, dazu die Ziele dieser App und am Ende die Datenquellen.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { moreView as kitMore } from '/kit/js/more.js';
import { usualYear } from './year-list.js';

/** TMDB verlangt Hinweis und Logo. Steht auch unter „Hilfe“, weil „Mehr“ am Rechner nicht in der Kopfzeile ist. */
export const sources = html`
  <p class="body-copy">Filmdaten, Plakate und Durchschnittswerte kommen von <a class="text-link" href="https://www.themoviedb.org" target="_blank" rel="noopener">TMDB</a>.</p>
  <p class="body-copy">Wo ein Titel läuft, stammt von <a class="text-link" href="https://www.justwatch.com/de" target="_blank" rel="noopener">JustWatch</a>.</p>
  <p class="body-copy">Bewertungen von IMDb und Rotten Tomatoes kommen über OMDb (omdbapi.com), Lizenz CC BY-NC 4.0.</p>
  <img class="tmdb-logo" src="/icons/tmdb.svg" alt="The Movie Database (TMDB)">
  <p class="hint" lang="en">This product uses the TMDB API but is not endorsed or certified by TMDB.</p>`;

let tips = null; // Offene Empfehlungen von Besuchern geteilter Regale.

const view = kitMore({
  groups: () => [
    { label: 'Ansehen', items: [{ label: 'Statistik', href: '#/statistik' }, { label: `Watchlist ${usualYear()}`, href: '#/jahr' }, { label: 'Gruppen', href: '#/gruppen' }, { label: 'Regale teilen', href: '#/teilen', count: tips }] },
    { label: 'Neues', items: [{ label: 'Neu für dich', href: '#/neu' }, { label: 'Kommende Starts', href: '#/starts' }] },
  ],
});

export async function moreView(ctx) {
  const open = await api.get('/api/shares/tipps', { signal: ctx.signal }).catch(() => []);
  if (ctx.signal.aborted) return;
  tips = open.length ? `${open.length} ${open.length === 1 ? 'Empfehlung' : 'Empfehlungen'}` : null;
  await view(ctx);
  if (ctx.signal.aborted) return;
  const section = document.createElement('section');
  section.className = 'stack stack--tight';
  $('.stack--loose', ctx.root).append(render(section, html`<h2 class="shelf-title">Datenquelle</h2>${sources}`));
}
