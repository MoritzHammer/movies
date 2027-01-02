import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { openModal } from '/kit/js/ui.js';
import { filmInfo, filmLink, openViewing, poster } from './film.js';
import { openOwn } from './own.js';

const WAIT = 300; // Millisekunden nach dem letzten Buchstaben
let nextId = 0;

const LABELS = { film: 'Film', serie: 'Serie' };

/**
 * Suchfeld mit Treffern. Gibt eine Funktion zurück, die laufende Anfragen beendet.
 * kind zeigt nur Filme oder nur Serien. suggestions stehen da, solange nichts gesucht wird.
 * An der Funktion hängt ready: fertig, sobald die ersten Treffer da sind.
 * onPick bekommt den Titel und, außer bei selbst Eingetragenem, die angetippte Zeile.
 */
export function mountSearch(el, { query = '', kind = '', suggestions = [], hint = '', onQuery, onPick }) {
  const id = `film-search-${++nextId}`;
  let films = suggestions;
  let page = 1;
  let timer;
  let controller = new AbortController();

  render(el, html`
    <form class="field" role="search"><label for="${id}">${LABELS[kind] ?? 'Film oder Serie'}</label><input class="input" id="${id}" data-query type="search" enterkeyhint="search" autocomplete="off" maxlength="200" placeholder="Titel, auch im Original" value="${query}"></form>
    <p class="meta-label" role="status"></p>
    <div data-hits></div>
    <div data-own hidden><button type="button" class="btn">Nicht dabei? Selbst eintragen</button></div>`);
  const input = $('input', el);
  const status = $('[role="status"]', el);
  const hits = $('[data-hits]', el);
  const own = $('[data-own]', el);

  const draw = (more) => {
    render(hits, films.length || more ? html`
      <ul class="list">${films.map((f, i) => html`
        <li><button type="button" class="list-row" data-film="${i}">
          ${poster(f)}
          <span class="grow film-main"><span class="list-row-title">${f.title}</span><span class="meta-label">${filmInfo(f)}</span></span>
          ${f.rating ? starsText(f.rating) : f.seen ? html`<span class="badge badge--done">Gesehen</span>` : f.watchlist ? html`<span class="badge badge--active">Watchlist</span>` : ''}
        </button></li>`)}</ul>
      ${more ? html`<div class="form-actions"><button type="button" class="btn" data-more>Mehr Treffer</button></div>` : ''}` : html``);
  };

  const showSuggestions = () => {
    films = suggestions;
    status.textContent = films.length ? hint : '';
    draw(false);
  };

  const load = async (nextPage) => {
    clearTimeout(timer);
    controller.abort();
    controller = new AbortController();
    const { signal } = controller;
    const q = input.value.trim();
    onQuery?.(q);
    own.hidden = true;
    if (!q) { showSuggestions(); return; }
    status.textContent = 'Suche läuft …';
    try {
      const found = await api.get(`/api/search?${new URLSearchParams({ q, page: nextPage })}`, { signal });
      if (signal.aborted) return;
      const from = nextPage === 1 ? 0 : films.length;
      page = nextPage;
      films = [...films.slice(0, from), ...found.results.filter((f) => !kind || f.kind === kind)];
      status.textContent = found.problem ? found.problem : films.length ? '' : found.more ? `Noch nichts zu „${q}“ dabei.` : `Nichts zu „${q}“ gefunden.`;
      draw(found.more);
      if (from && films.length > from) $(`[data-film="${from}"]`, hits)?.focus({ preventScroll: true });
    } catch (err) {
      if (signal.aborted) return;
      films = [];
      status.textContent = '';
      render(hits, html`<div class="alert-box" role="alert"><span>${err.message}</span><button type="button" class="btn" data-retry>Erneut versuchen</button></div>`);
    }
    own.hidden = false;
  };

  input.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(load, WAIT, 1); });
  $('form', el).addEventListener('submit', (e) => {
    e.preventDefault();
    input.blur(); // schließt die Tastatur, damit die Treffer Platz haben
    load(1);
  });
  hits.addEventListener('click', (e) => {
    const film = e.target.closest('[data-film]');
    if (film) onPick(films[film.dataset.film], film);
    else if (e.target.closest('[data-more]')) load(page + 1);
    else if (e.target.closest('[data-retry]')) load(1);
  });
  $('button', own).addEventListener('click', async () => {
    const film = await openOwn({ name: input.value.trim(), kind });
    if (film) onPick(film);
  });
  const ready = query ? load(1) : showSuggestions();
  return Object.assign(() => { clearTimeout(timer); controller.abort(); }, { ready });
}

const LAST_KEY = 'movies.zuletzt-gesucht';
const KEEP = 8;
const readLast = () => { try { return JSON.parse(localStorage.getItem(LAST_KEY)) ?? []; } catch { return []; } };

/** Nur für die Anzeige der Zeile. Sterne und Status fehlen, sie wären bald veraltet. */
function remember({ kind, tmdb_id, title, original_title, year, poster: path }) {
  const rest = readLast().filter((f) => f.kind !== kind || f.tmdb_id !== tmdb_id);
  localStorage.setItem(LAST_KEY, JSON.stringify([{ kind, tmdb_id, title, original_title, year, poster: path }, ...rest].slice(0, KEEP)));
}

/** Suchfeld in der Kopfzeile, nur am Rechner. */
export function initHeaderSearch() {
  const form = $('.nav-search');
  const input = $('input', form);
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const q = input.value.trim();
    input.value = '';
    location.hash = q ? `#/suche?${new URLSearchParams({ q })}` : '#/suche';
  });
}

export async function searchView({ root, query, onLeave }) {
  render(root, html`<div class="page-head"><h1 class="section-title">Suche</h1></div><div class="stack narrow"></div>`);
  const stop = mountSearch($('.stack', root), {
    query: query.get('q') || '',
    suggestions: readLast(),
    hint: 'Zuletzt geöffnet',
    // Steht in der Adresse, damit Neuladen und Zurück die Treffer behalten.
    onQuery: (q) => history.replaceState(null, '', q ? `#/suche?${new URLSearchParams({ q })}` : '#/suche'),
    onPick: (film) => { remember(film); location.hash = filmLink(film); },
  });
  onLeave(stop);
  // Am Rechner tippt man gleich weiter.
  if (matchMedia('(min-width: 961px) and (pointer: fine)').matches) $('[data-query]', root).focus();
  await stop.ready; // Erst dann steht nach dem Schnellmenü wieder alles an seiner Stelle.
}

/** „+ Film“: suchen, antippen, eintragen oder vormerken. Abbrechen beim Eintragen führt zurück zu den Treffern. */
export async function openAddFilm({ onChanged }) {
  const modal = openModal({ title: 'Film oder Serie', body: html`<div class="stack search-dialog"></div>` });
  const stop = mountSearch($('.search-dialog', modal.el), {
    onPick: async (film) => { if (await openViewing({ film, offerWatchlist: true, onChanged }).done) modal.close(); },
  });
  $('[data-query]', modal.el).focus();
  await modal.done;
  stop();
}
