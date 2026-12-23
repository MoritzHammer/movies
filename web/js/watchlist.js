import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { filmInfo, filmLink, openViewing, poster } from './film.js';

const row = (f) => html`
  <li class="list-row">
    <a class="grow film-link" href="${filmLink(f)}">${poster(f)}<span class="grow film-main"><span class="list-row-title">${f.title}</span><span class="meta-label">${filmInfo(f)}</span></span></a>
    <button type="button" class="btn" data-seen="${f.id}" aria-label="„${f.title}“ gesehen">Gesehen</button>
  </li>`;

export async function watchlistView({ root, signal }) {
  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    const films = await api.get('/api/watchlist', { signal });
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">Watchlist</h1><span class="meta-label">${films.length === 1 ? '1 Titel' : `${films.length} Titel`}</span></div>
      ${films.length ? html`<ul class="list">${films.map(row)}</ul>` : html`
        <div class="state-box"><h2 class="panel-title">Noch nichts vorgemerkt</h2><p class="body-copy">Mit „+ Film“ suchst du etwas aus und tippst auf „Auf die Watchlist“.</p></div>`}`);
    for (const btn of root.querySelectorAll('[data-seen]')) {
      const film = films.find((f) => f.id === Number(btn.dataset.seen));
      btn.addEventListener('click', () => openViewing({
        film: { ...film, id: null },
        onChanged: async () => { await load(); $('h1', root)?.focus({ preventScroll: true }); },
      }));
    }
  };
  await load();
}
