// Sammlung: jeder Titel einmal als Plakat, aus Tagebuch und Watchlist. Geht dadurch auch offline.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { openModal } from '/kit/js/ui.js';
import { filmInfo, filmLink, poster } from './film.js';
import { applyFilters, askFilters, KIND, readFilters, STARS } from './filters.js';
import { mountNewsHint } from './news.js';
import { ICONS, latest, mountStatus, nextSeason, statusOf } from './status.js';

const SORT_KEY = 'movies.sammlung';
const TABS = [['', 'Alle'], ['laeuft', 'Läuft'], ['gesehen', 'Gesehen'], ['watchlist', 'Watchlist']];
const FILTERS = [KIND, STARS];
/** Fehlt eine Angabe, steht der Titel am Ende. Bei Gleichstand gilt die Reihenfolge von „Zuletzt“. */
const by = (value) => (a, b) => (value(a) ?? 1e9) - (value(b) ?? 1e9);
const SORTS = {
  neu: ['Zuletzt gesehen oder hinzugefügt', () => 0],
  sterne: ['Deine besten zuerst', by((f) => (f.rating ? -f.rating : null))],
  beste: ['Beste bei TMDB', by((f) => (f.tmdb_votes > 0 ? -f.tmdb_rating : null))],
  kurz: ['Kürzeste zuerst', by((f) => f.runtime)],
  titel: ['Titel von A bis Z', (a, b) => a.title.localeCompare(b.title, 'de')],
};
const EMPTY = {
  '': ['Noch nichts in der Sammlung', 'Mit „+ Film“ trägst du ein, was du gesehen hast oder noch sehen willst.'],
  laeuft: ['Du schaust gerade keine Serie', 'Tippe bei einer Serie auf „Schaue ich“, dann steht sie hier.'],
  gesehen: ['Noch nichts eingetragen', 'Mit „+ Film“ trägst du ein, was du gesehen hast.'],
  watchlist: ['Noch nichts vorgemerkt', 'Mit „+ Film“ suchst du etwas aus und tippst auf „Auf die Watchlist“.'],
};

const keyOf = (film) => `${film.kind}/${film.tmdb_id}`;

/** Beide Listen kommen mit dem Neuesten zuerst. day ist der Tag, an dem sich zuletzt etwas tat. */
function merge(diary, watchlist) {
  const titles = new Map();
  for (const entry of diary) {
    const film = titles.get(keyOf(entry));
    if (film) film.viewings.push(entry);
    else titles.set(keyOf(entry), { ...entry, watchlist_id: null, started: false, viewings: [entry], day: entry.watched_on });
  }
  for (const item of watchlist) {
    const { viewings = [], day = '' } = titles.get(keyOf(item)) ?? {};
    titles.set(keyOf(item), { ...item, watchlist_id: item.id, viewings, day: [day, item.added_on ?? ''].sort().at(-1) });
  }
  return [...titles.values()]
    .map((film) => ({ ...film, id: null, season: null, rating: latest(film.viewings)?.rating ?? null }))
    .sort((a, b) => b.day.localeCompare(a.day));
}

/** Gelb für Sterne, Blau für Laufendes, sonst ein Zeichen. */
function tag(film) {
  const status = statusOf(film);
  if (status === 'laeuft') return html`<span class="badge badge--active">${nextSeason(film) ? `Staffel ${nextSeason(film)}` : 'Läuft'}</span>`;
  if (status === 'gesehen' && film.rating) return html`<span class="badge badge--mark">${starsText(film.rating)}</span>`;
  return html`<span class="badge badge--icon">${ICONS[status]}<span class="visually-hidden">${status === 'gesehen' ? 'Gesehen' : 'Watchlist'}</span></span>`;
}

const card = (film) => html`
  <li data-key="${keyOf(film)}"><a href="${filmLink(film)}"><span class="visually-hidden">${film.title}</span>${poster(film, 'w342', film.title)}${tag(film)}</a></li>`;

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

export async function collectionView({ root, query, signal }) {
  let status = TABS.some(([key]) => key === query.get('status')) ? query.get('status') : '';
  let active = readFilters(FILTERS, query);
  let all = [];
  let news = null;
  let stale = false; // Etwas hat sich geändert, während die Maus auf einem Plakat steht.

  const fetchAll = async () => {
    const [diary, watchlist] = await Promise.all([api.get('/api/diary', { signal }), api.get('/api/watchlist', { signal })]);
    all = merge(diary, watchlist);
  };
  const reload = async () => { if (signal.aborted) return; await fetchAll(); draw(); };
  const loadNews = () => api.get('/api/news', { signal }).then((found) => { news = found; drawNews(); }).catch(() => {});
  const drawNews = () => mountNewsHint($('[data-news]', root), status ? null : news, async () => { await reload(); await loadNews(); });

  const go = (nextStatus, nextActive) => {
    status = nextStatus;
    active = nextActive;
    // Steht in der Adresse, damit Zurück von einem Titel die Auswahl behält.
    const params = new URLSearchParams({ ...(status && { status }), ...active });
    history.replaceState(null, '', params.size ? `#/?${params}` : '#/');
    draw();
  };

  /** Mit der Maus: Angaben, Sterne und Status direkt auf dem Plakat. Am Handy führt der Tipp zur Seite. */
  const openCard = (li) => {
    const film = all.find((f) => keyOf(f) === li.dataset.key);
    const over = document.createElement('div');
    over.className = 'wall-over';
    render(over, html`<p class="wall-title">${film.title}</p><p class="wall-info">${[film.year, film.runtime && `${film.runtime} Min.`].filter(Boolean).join(' · ')}</p><div class="wall-status"></div>`);
    li.append(over);
    mountStatus($('.wall-status', over), {
      film,
      refresh: async () => {
        if (signal.aborted) return null;
        await fetchAll();
        // Das Plakat bleibt stehen, bis die Maus weg ist, sonst träfe der nächste Klick etwas anderes.
        if (over.isConnected && li.matches(':hover')) stale = true; else draw();
        return all.find((f) => keyOf(f) === li.dataset.key) ?? { ...film, viewings: [], watchlist_id: null, started: false };
      },
    });
    li.addEventListener('pointerleave', () => { over.remove(); if (stale) draw(); }, { once: true });
  };

  function draw() {
    if (signal.aborted) return;
    stale = false;
    const saved = localStorage.getItem(SORT_KEY);
    const sort = Object.hasOwn(SORTS, saved ?? '') ? saved : 'neu';
    const inTab = all.filter((f) => !status || (status === 'gesehen' ? f.viewings.length : statusOf(f) === status));
    const films = applyFilters(FILTERS, active, inTab).sort(SORTS[sort][1]);
    const count = Object.keys(active).length;
    const [emptyTitle, emptyText] = EMPTY[status];
    render(root, html`
      <h1 class="visually-hidden" tabindex="-1">Sammlung</h1>
      <div class="wall-bar">
        <div class="seg-group" role="group" aria-label="Auswahl">${TABS.map(([key, label]) => html`<button type="button" data-tab-status="${key}" aria-pressed="${String(key === status)}">${label}</button>`)}</div>
        <div class="wall-actions">
          ${status === 'watchlist' && films.length > 1 ? html`<button type="button" class="icon-btn" data-random aria-label="Zufallstipp" title="Zufallstipp"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M3 7h4l10 10h4M3 17h4l3-3M14 10l3-3h4M18 4l3 3-3 3M18 14l3 3-3 3"/></svg></button>` : ''}
          <button type="button" class="icon-btn" data-filter aria-label="${count ? `Sortieren und filtern, ${count} aktiv` : 'Sortieren und filtern'}" title="Sortieren und filtern" aria-pressed="${String(count > 0)}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 6h16M7 12h10M10 18h4"/></svg></button>
        </div>
      </div>
      <div data-news></div>
      <p class="visually-hidden" role="status">${films.length === 1 ? '1 Titel' : `${films.length} Titel`}</p>
      ${films.length ? html`<ul class="wall">${films.map(card)}</ul>`
        : count && inTab.length ? html`<div class="state-box"><h2 class="panel-title">Kein Titel passt</h2><button type="button" class="btn" data-clear>Filter zurücksetzen</button></div>`
          : html`<div class="state-box"><h2 class="panel-title">${emptyTitle}</h2><p class="body-copy">${emptyText}</p></div>`}`);
    drawNews();

    for (const btn of root.querySelectorAll('[data-tab-status]')) {
      btn.addEventListener('click', () => { go(btn.dataset.tabStatus, active); $(`[data-tab-status="${status}"]`, root).focus({ preventScroll: true }); });
    }
    $('[data-random]', root)?.addEventListener('click', () => openTip(films));
    $('[data-clear]', root)?.addEventListener('click', () => { go(status, {}); $('[data-filter]', root).focus(); });
    $('[data-filter]', root).addEventListener('click', async () => {
      const next = await askFilters({ filters: FILTERS, all, active, sorts: Object.entries(SORTS).map(([key, [label]]) => [key, label]), sort });
      if (!next || signal.aborted) return;
      const { sort: chosen = 'neu', ...filters } = next;
      localStorage.setItem(SORT_KEY, chosen);
      go(status, filters);
      $('[data-filter]', root).focus();
    });
    for (const li of root.querySelectorAll('.wall > li')) {
      li.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse' && !$('.wall-over', li)) openCard(li); });
    }
  }

  await fetchAll();
  draw();
  // Kommt nach, damit die Sammlung nicht auf Jellyfin wartet. Ohne Antwort fehlt nur der Hinweis.
  loadNews();
}
