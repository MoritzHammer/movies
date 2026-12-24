import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { openModal } from '/kit/js/ui.js';
import { filmInfo, filmLink, openViewing, poster } from './film.js';

const SORT_KEY = 'movies.watchlist';
/** Fehlt eine Angabe, steht der Titel am Ende. Der Server liefert zuletzt Hinzugefügtes zuerst. */
const by = (value) => (a, b) => (value(a) ?? 1e9) - (value(b) ?? 1e9);
const SORTS = {
  neu: ['Zuletzt hinzugefügt', () => 0],
  kurz: ['Kürzeste zuerst', by((f) => f.runtime)],
  beste: ['Beste bei TMDB', by((f) => (f.tmdb_votes > 0 ? -f.tmdb_rating : null))],
};

const next = (f) => (f.started && f.next_season ? `Als Nächstes Staffel ${f.next_season} · ` : '');
const row = (f) => html`
  <li class="list-row">
    <a class="grow film-link" href="${filmLink(f)}">${poster(f)}<span class="grow film-main"><span class="list-row-title">${f.title}</span><span class="meta-label">${next(f)}${filmInfo(f)}</span></span></a>
    <button type="button" class="btn" data-seen="${f.id}" aria-label="„${f.title}“ gesehen">Gesehen</button>
  </li>`;

/** Zieht einen Titel. „Noch einmal“ nimmt nie denselben zweimal hintereinander. */
function openTip(films) {
  const modal = openModal({ title: 'Zufallstipp', size: 'small', body: html`<div class="stack" data-tip></div>` });
  const el = $('[data-tip]', modal.el);
  let last;
  const draw = () => {
    const rest = films.filter((f) => f !== last);
    last = rest[Math.floor(Math.random() * rest.length)];
    render(el, html`
      <div class="film-head" role="status">${poster(last, 'w342')}<div class="grow"><p class="serif-heading">${last.title}</p><p class="meta-label">${filmInfo(last)}</p></div></div>
      <div class="form-actions"><button type="button" class="btn" data-again>Noch einmal</button><a class="btn btn--primary" href="${filmLink(last)}">Ansehen</a></div>`);
    $('[data-again]', el).addEventListener('click', () => { draw(); $('[data-again]', el).focus(); });
    $('a', el).addEventListener('click', () => modal.close());
  };
  draw();
}

export async function watchlistView({ root, signal }) {
  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    const films = await api.get('/api/watchlist', { signal });
    const saved = localStorage.getItem(SORT_KEY);
    const sort = Object.hasOwn(SORTS, saved ?? '') ? saved : 'neu';
    const started = films.filter((f) => f.started);
    const waiting = films.filter((f) => !f.started);
    const sorted = waiting.toSorted(SORTS[sort][1]);
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">Watchlist</h1><span class="meta-label">${films.length === 1 ? '1 Titel' : `${films.length} Titel`}</span></div>
      ${started.length ? html`<section class="stack stack--tight watching"><h2 class="shelf-title">Schaue ich gerade</h2><ul class="list">${started.map(row)}</ul></section>` : ''}
      ${waiting.length ? html`<div class="stack">
        ${started.length ? html`<h2 class="shelf-title">Vorgemerkt</h2>` : ''}
        ${waiting.length > 1 ? html`<div class="row row--between">
          <select class="select sort-select" data-sort aria-label="Sortieren">${Object.entries(SORTS).map(([key, [label]]) => html`<option value="${key}" ${key === sort ? 'selected' : ''}>${label}</option>`)}</select>
          <button type="button" class="btn" data-random>Zufallstipp</button>
        </div>` : ''}
        <ul class="list">${sorted.map(row)}</ul></div>` : started.length ? '' : html`
        <div class="state-box"><h2 class="panel-title">Noch nichts vorgemerkt</h2><p class="body-copy">Mit „+ Film“ suchst du etwas aus und tippst auf „Auf die Watchlist“.</p></div>`}`);
    $('[data-sort]', root)?.addEventListener('change', async (e) => {
      localStorage.setItem(SORT_KEY, e.target.value);
      await load();
      $('[data-sort]', root)?.focus({ preventScroll: true });
    });
    $('[data-random]', root)?.addEventListener('click', () => openTip(waiting));
    for (const btn of root.querySelectorAll('[data-seen]')) {
      const film = films.find((f) => f.id === Number(btn.dataset.seen));
      btn.addEventListener('click', () => openViewing({
        film: { ...film, id: null, season: film.started ? film.next_season : null },
        onChanged: async () => { await load(); $('h1', root)?.focus({ preventScroll: true }); },
      }));
    }
  };
  await load();
}
