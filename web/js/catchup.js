// Nachtragen: früher Gesehenes antippen, ein Plakat nach dem anderen. Das Jahr gilt für alles, was danach angetippt wird, und darf fehlen.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { mountStars } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { dayText, filmLink, poster, yearOptions } from './film.js';
import { count } from './rated.js';
import { saveEntry } from './status.js';
import { catchupSwipe, catchupLink, MODES } from './catchup-swipe.js';

const WAIT = 300; // Millisekunden nach dem letzten Buchstaben
const ENOUGH = 12; // So viele neue Plakate kommen mindestens dazu, auch wenn man das meiste schon kennt.
const TRIES = 5;
const KINDS = [['film', 'Filme'], ['serie', 'Serien']];
const keyOf = (film) => `${film.kind}/${film.tmdb_id}`;

export async function catchupView(ctx) {
  const { root, query, signal, onLeave } = ctx;
  if (query.get('so') === 'wischen') { await catchupSwipe(ctx); return; }
  let year = /^-?\d{4}$/.test(query.get('jahr') ?? '') ? query.get('jahr') : '';
  let kind = query.get('art') === 'serie' ? 'serie' : 'film';
  let films = [];
  let page = 0; // Zuletzt geladene Seite
  let more = false;
  let last = null; // Zuletzt Angetipptes, dafür stehen unten die Sterne.
  let timer;
  let controller = new AbortController();
  const entries = new Map(); // Was hier eingetragen wurde: Titel und Eintrag.
  let queue = Promise.resolve();
  onLeave(() => { clearTimeout(timer); controller.abort(); });

  render(root, html`
    <div class="page-head"><h1 class="section-title">Nachtragen</h1><span class="meta-label" role="status" data-count></span></div>
    <div class="stack catchup">
      <div class="seg-group" role="group" aria-label="Wie nachtragen?">${MODES.map(([key, label]) => html`<button type="button" data-mode="${key}" aria-pressed="${!key}">${label}</button>`)}</div>
      <p class="body-copy">Tippe an, was du schon gesehen hast. Es steht sofort im Tagebuch. Bei Letterboxd oder IMDb geht es schneller mit dem <a class="text-link" href="#/settings/werkzeuge?sec=sec-import">Import</a>.</p>
      <div class="catchup-bar">
        <div class="field"><label for="catchup-year">Wann gesehen?</label><select class="select" id="catchup-year"><option value="">Weiß ich nicht mehr</option>${yearOptions(year)}</select></div>
        <form class="field" role="search"><label for="catchup-search">Titel suchen</label><input class="input" type="search" id="catchup-search" enterkeyhint="search" autocomplete="off" maxlength="200"></form>
        <div class="seg-group" role="group" aria-label="Filme oder Serien">${KINDS.map(([key, label]) => html`<button type="button" data-kind="${key}" aria-pressed="${key === kind}">${label}</button>`)}</div>
      </div>
      <div class="stack" data-films></div>
      <div class="catchup-last" data-last hidden></div>
    </div>`);
  const input = $('#catchup-search', root);
  const grid = $('[data-films]', root);
  const lastBar = $('[data-last]', root);

  const card = (film, i) => {
    const entry = entries.get(keyOf(film));
    const label = film.kind === 'serie' ? `${film.title}, Serie` : film.title;
    // Schon vorher Gesehenes kommt nur bei der Suche vor. Ein zweiter Eintrag entsteht auf der Seite des Titels.
    if (film.seen && !entry) return html`<li><a href="${filmLink(film)}"><span class="visually-hidden">${label}, schon im Tagebuch</span>${poster(film, 'w342')}<span class="badge badge--season" aria-hidden="true">Im Tagebuch</span></a></li>`;
    return html`<li><button type="button" class="catchup-film" data-film="${i}" aria-label="${label}" aria-pressed="${Boolean(entry)}">${poster(film, 'w342')}${entry ? html`<span class="badge badge--done">${entry.watched_on ? dayText(entry.watched_on) : 'Gesehen'}</span>` : ''}</button></li>`;
  };
  const draw = (message = '') => {
    const focused = grid.contains(document.activeElement) && document.activeElement.dataset.film;
    render(grid, html`
      ${films.length ? html`<ul class="wall">${films.map(card)}</ul>` : message ? html`<p class="body-copy" role="status">${message}</p>` : ''}
      ${more ? html`<div class="form-actions"><button type="button" class="btn" data-more>Mehr anzeigen</button></div>` : ''}`);
    if (focused) $(`[data-film="${focused}"]`, grid)?.focus({ preventScroll: true });
    $('[data-count]', root).textContent = entries.size ? `${count(entries.size, 'Titel', 'Titel')} eingetragen` : '';
  };

  const drawLast = () => {
    const entry = last && entries.get(keyOf(last));
    lastBar.hidden = !entry;
    if (!entry) { render(lastBar, html``); return; }
    render(lastBar, html`<p class="list-row-title">${last.title}</p><div data-stars></div>`);
    const film = last;
    mountStars($('[data-stars]', lastBar), { value: entry.rating, onChange: (rating) => {
      const before = entry.rating;
      entry.rating = rating;
      save(film, async () => { if (entry.id) await saveEntry(entry, { rating }); }, () => { entry.rating = before; });
    } });
  };

  /** Gezeigt wird sofort, gespeichert der Reihe nach. Geht etwas schief, steht es wieder wie vorher da. */
  const save = (film, work, undo) => {
    queue = queue.then(work).catch((err) => {
      undo();
      if (signal.aborted) return;
      draw();
      drawLast();
      toast(`„${film.title}“: ${err.message}`, { kind: 'error' });
    });
  };
  const toggle = (film) => {
    const key = keyOf(film);
    const old = entries.get(key);
    const before = last;
    if (old) {
      entries.delete(key);
      if (last === film) last = null;
      save(film, async () => {
        if (!old.id) return;
        await api.del(`/api/diary/${old.id}`);
        if (old.watchlist_id) await api.post(`/api/watchlist/${old.watchlist_id}/restore`);
      }, () => { entries.set(key, old); });
    } else {
      const entry = { watched_on: year, rating: null, note: null, season: null };
      entries.set(key, entry);
      last = film;
      save(film, async () => { Object.assign(entry, await api.post('/api/diary', { kind: film.kind, tmdb_id: film.tmdb_id, watched_on: entry.watched_on, rating: null })); },
        () => { entries.delete(key); if (last === film) last = before; });
    }
    draw();
    drawLast();
  };

  const load = async (fresh) => {
    clearTimeout(timer);
    controller.abort();
    controller = new AbortController();
    const mine = controller.signal;
    const q = input.value.trim();
    const from = fresh ? 0 : films.length;
    if (fresh) { page = 0; films = []; more = false; draw('Lädt …'); }
    const known = new Set(films.map(keyOf));
    try {
      const found = [];
      do {
        const next = page + 1;
        const result = await api.get(q ? `/api/search?${new URLSearchParams({ q, page: next })}` : `/api/catchup?${new URLSearchParams({ kind, page: next })}`, { signal: mine });
        if (mine.aborted) return;
        page = next;
        more = result.more;
        for (const film of q ? result.results : result.entries) {
          // Bekanntes steht nicht im Weg, außer man sucht danach oder hat es gerade erst angetippt.
          if (known.has(keyOf(film)) || (!q && film.seen && !entries.has(keyOf(film)))) continue;
          known.add(keyOf(film));
          found.push(film);
        }
      } while (!q && more && found.length < ENOUGH && page % TRIES);
      films = [...films, ...found];
      draw(q ? `Nichts zu „${q}“ gefunden.` : 'Hier fehlt nichts mehr. Alles andere findest du über die Suche.');
      if (from) $(`[data-film="${from}"]`, grid)?.focus({ preventScroll: true });
    } catch (err) {
      if (mine.aborted || signal.aborted) return;
      if (!fresh) { toast(err.message, { kind: 'error' }); return; }
      render(grid, html`<div class="alert-box" role="alert"><span>${err.message}</span><button type="button" class="btn" data-retry>Erneut versuchen</button></div>`);
    }
  };

  const address = () => history.replaceState(null, '', catchupLink({ jahr: year, art: kind }));
  $('[data-mode="wischen"]', root).addEventListener('click', () => { location.replace(catchupLink({ so: 'wischen', jahr: year, art: kind })); });
  $('#catchup-year', root).addEventListener('change', (e) => { year = e.target.value; address(); });
  input.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(load, WAIT, true); });
  $('form', root).addEventListener('submit', (e) => { e.preventDefault(); input.blur(); load(true); });
  for (const btn of root.querySelectorAll('[data-kind]')) {
    btn.addEventListener('click', () => {
      kind = btn.dataset.kind;
      for (const other of root.querySelectorAll('[data-kind]')) other.setAttribute('aria-pressed', String(other === btn));
      input.value = '';
      address();
      load(true);
    });
  }
  grid.addEventListener('click', (e) => {
    const film = e.target.closest('[data-film]');
    if (film) toggle(films[film.dataset.film]);
    else if (e.target.closest('[data-more]')) load(false);
    else if (e.target.closest('[data-retry]')) load(true);
  });
  await load(true);
}
