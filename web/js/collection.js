// Sammlung: jeder Titel einmal als Plakat, aus Tagebuch und Watchlist. Geht dadurch auch offline.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { starsText } from '/kit/js/stars.js';
import { openModal } from '/kit/js/ui.js';
import { filmInfo, filmLink, poster } from './film.js';
import { applyFilters, askFilters, KIND, readFilters, STARS } from './filters.js';
import { loadJellyfin } from './jellyfin.js';
import { mountNewsHint } from './news.js';
import { priorityBadge } from './priority.js';
import { positionShort, positionText } from './position.js';
import { justWatch, loadStreaming, logo } from './streaming.js';
import { ICONS, latest, mountStatus, nextSeason, statusOf } from './status.js';
import { usualYear } from './year-list.js';

const SORT_KEY = 'movies.sammlung';
const TABS = [['', 'Alle'], ['laeuft', 'Läuft'], ['gesehen', 'Gesehen'], ['watchlist', 'Watchlist']];
const REST = { key: 'stand', label: 'Angefangene Serien', options: () => [['pausiert', 'Pausiert'], ['abgebrochen', 'Abgebrochen']], test: (f, v) => statusOf(f) === v };
const FILTERS = [KIND, STARS, REST];
/** Jede Liste merkt sich ihre Sortierung: Watchlist und „Wieder schauen“ beginnen nach Priorität, alles andere mit dem Neuesten. */
const sortKey = (list) => (list ? `${SORT_KEY}.${list}` : SORT_KEY);
/** Fehlt eine Angabe, steht der Titel am Ende. Bei Gleichstand gilt die Reihenfolge von „Zuletzt“. */
const by = (value) => (a, b) => (value(a) ?? 1e9) - (value(b) ?? 1e9);
const SORTS = {
  neu: ['Zuletzt gesehen oder hinzugefügt', () => 0],
  prio: ['Priorität, höchste zuerst', by((f) => (f.priority ? -f.priority : null))],
  sterne: ['Deine besten zuerst', by((f) => (f.rating ? -f.rating : null))],
  beste: ['Beste bei TMDB', by((f) => (f.tmdb_votes > 0 ? -f.tmdb_rating : null))],
  kurz: ['Kürzeste zuerst', by((f) => f.runtime)],
  titel: ['Titel von A bis Z', (a, b) => a.title.localeCompare(b.title, 'de')],
};
const EMPTY = {
  '': ['Noch nichts in der Sammlung', 'Mit „+ Film“ trägst du ein, was du gesehen hast oder noch sehen willst.'],
  laeuft: ['Du schaust gerade nichts', 'Tippe bei einem Titel auf „Schaue ich“, dann steht er hier.'],
  gesehen: ['Noch nichts eingetragen', 'Mit „+ Film“ trägst du ein, was du gesehen hast.'],
  wieder: ['Nichts zum Wiederschauen', 'Wähle auf der Seite eines gesehenen Titels, wie bald du ihn wieder schauen willst.'],
  watchlist: ['Noch nichts vorgemerkt', 'Mit „+ Film“ suchst du etwas aus und tippst auf „Auf die Watchlist“.'],
};

const keyOf = (film) => `${film.kind}/${film.tmdb_id}`;

/** Beide Listen kommen mit dem Neuesten zuerst. day ist der Tag, an dem sich zuletzt etwas tat. */
function merge(diary, watchlist) {
  const titles = new Map();
  for (const entry of diary) {
    const film = titles.get(keyOf(entry));
    if (film) film.viewings.push(entry);
    else titles.set(keyOf(entry), { ...entry, watchlist_id: null, started: false, state: null, viewings: [entry], day: entry.watched_on });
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
export function tag(film, services) {
  const status = statusOf(film);
  if (status === 'watchlist' && services) return html`<span class="badge badge--service">${logo(services[0])}<span class="${services[0].logo ? 'visually-hidden' : ''}">Läuft bei ${services[0].name}</span></span>`;
  if (status === 'laeuft' && positionText(film)) return html`<span class="badge badge--active"><span aria-hidden="true">${positionShort(film)}</span><span class="visually-hidden">${positionText(film)}</span></span>`;
  if (status === 'laeuft') return html`<span class="badge badge--active">${nextSeason(film) ? `Staffel ${nextSeason(film)}` : 'Läuft'}</span>`;
  if (status === 'pausiert') return html`<span class="badge badge--rest">Pausiert</span>`;
  if (status === 'abgebrochen') return html`<span class="badge badge--stopped">Abgebrochen</span>`;
  if (status === 'gesehen' && film.rating) return html`<span class="badge badge--mark">${starsText(film.rating)}</span>`;
  return html`<span class="badge badge--icon">${ICONS[status]}<span class="visually-hidden">${status === 'gesehen' ? 'Gesehen' : 'Watchlist'}</span></span>`;
}

/** Gesehenes, das man bald noch einmal sehen will. */
const isAgain = (film) => statusOf(film) === 'gesehen' && !!film.priority;

/** listed: unter „Watchlist“ sagt das Lesezeichen auf jedem Plakat nichts mehr. */
const card = (film, services, again, listed) => html`
  <li data-key="${keyOf(film)}"><a href="${filmLink(film)}"><span class="visually-hidden">${film.title}</span>${poster(film, 'w342')}${listed && !services ? '' : tag(film, services)}${again || statusOf(film) === 'watchlist' ? priorityBadge(film) : ''}</a></li>`;

/** Zieht einen Titel. „Noch einmal“ nimmt nie denselben zweimal hintereinander. */
function openTip(films, placesOf) {
  const modal = openModal({ title: 'Zufallstipp', size: 'small', body: html`<div class="stack" data-tip></div>` });
  const el = $('[data-tip]', modal.el);
  let last;
  const draw = () => {
    const rest = films.filter((f) => f !== last);
    last = rest[Math.floor(Math.random() * rest.length)];
    const on = placesOf(last);
    render(el, html`
      <div class="film-head" role="status">${poster(last, 'w342')}<div class="grow"><p class="serif-heading">${last.title}</p><p class="meta-label">${filmInfo(last)}</p>${on ? html`<p class="body-copy">Läuft bei ${on.map((s) => s.name).join(', ')}</p>` : ''}</div></div>
      <div class="form-actions"><button type="button" class="btn" data-again>Noch einmal</button><a class="btn btn--primary" href="${filmLink(last)}">Ansehen</a></div>
      <a class="btn" href="#/heute">Nach Zeit und Lust auswählen</a>`);
    $('[data-again]', el).addEventListener('click', () => { draw(); $('[data-again]', el).focus(); });
    for (const link of el.querySelectorAll('a')) link.addEventListener('click', () => modal.close());
  };
  draw();
}

export async function collectionView({ root, query, signal }) {
  let status = TABS.some(([key]) => key === query.get('status')) ? query.get('status') : '';
  let active = readFilters(FILTERS, query);
  let onlyMine = query.get('dienste') === '1';
  let onlyJellyfin = query.get('jellyfin') === '1';
  let onlyAgain = query.get('wieder') === '1';
  let streaming = null; // null heißt: noch nicht geladen
  let jellyfin = null;
  let all = [];
  let news = null;
  let stale = false; // Etwas hat sich geändert, während die Maus auf einem Plakat steht.

  const fetchAll = async () => {
    const [diary, watchlist] = await Promise.all([api.get('/api/diary', { signal }), api.get('/api/watchlist', { signal })]);
    all = merge(diary, watchlist);
  };
  /** Nur auf der Watchlist gebraucht. Beim ersten Mal fragt der Server jeden Titel ab, das dauert etwas. */
  const loadServices = () => {
    const redraw = () => { if (status === 'watchlist') draw(); };
    return Promise.all([
      loadStreaming(signal).then((found) => { streaming = found; }, (err) => { streaming = { chosen: true, titles: new Map(), problem: err.message }; }).then(redraw),
      // Ohne Antwort fehlt nur der Knopf. Wer schon filtert, sieht dann wieder alles.
      loadJellyfin(signal).catch(() => ({ connected: false })).then((found) => { jellyfin = found; redraw(); }),
    ]);
  };
  /** Wo der Titel läuft, das eigene Jellyfin zuerst. */
  const placesOf = (film) => {
    const places = [...(jellyfin?.titles?.has(keyOf(film)) ? [{ name: 'Jellyfin', logo: null }] : []), ...(streaming?.titles.get(keyOf(film)) ?? [])];
    return places.length ? places : null;
  };
  const reload = async () => { if (signal.aborted) return; await fetchAll(); draw(); if (status === 'watchlist') await loadServices(); };
  const loadNews = () => api.get('/api/news', { signal }).then((found) => { news = found; drawNews(); }).catch(() => {});
  const drawNews = () => mountNewsHint($('[data-news]', root), status ? null : news, async () => { await reload(); await loadNews(); });

  const go = (nextStatus, nextActive) => {
    status = nextStatus;
    active = nextActive;
    // Steht in der Adresse, damit Zurück von einem Titel die Auswahl behält.
    const params = new URLSearchParams({ ...(status && { status }), ...(status === 'watchlist' && onlyMine && { dienste: '1' }), ...(status === 'watchlist' && onlyJellyfin && { jellyfin: '1' }), ...(status === 'gesehen' && onlyAgain && { wieder: '1' }), ...active });
    history.replaceState(null, '', params.size ? `#/?${params}` : '#/');
    draw();
    if (status === 'watchlist' && !streaming) loadServices();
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
        return all.find((f) => keyOf(f) === li.dataset.key) ?? { ...film, viewings: [], watchlist_id: null, started: false, state: null };
      },
    });
    li.addEventListener('pointerleave', () => { over.remove(); if (stale) draw(); }, { once: true });
  };

  function draw() {
    if (signal.aborted) return;
    stale = false;
    const again = status === 'gesehen' && onlyAgain;
    const list = again ? 'wieder' : status === 'watchlist' ? status : '';
    const saved = localStorage.getItem(sortKey(list));
    const usual = list ? 'prio' : 'neu';
    const sort = Object.hasOwn(SORTS, saved ?? '') ? saved : usual;
    const inTab = all.filter((f) => !status || (status === 'gesehen' ? f.viewings.length && (!again || isAgain(f)) : statusOf(f) === status));
    const listed = status === 'watchlist';
    // Ohne gewählte Dienste gäbe es nichts zu zeigen, dann bleibt alles stehen.
    const mine = listed && onlyMine && streaming?.chosen !== false;
    const there = listed && onlyJellyfin && jellyfin?.connected !== false;
    const films = applyFilters(FILTERS, active, inTab).filter((f) => (!mine || streaming?.titles.has(keyOf(f))) && (!there || jellyfin?.titles.has(keyOf(f)))).sort(SORTS[sort][1]);
    const focused = root.contains(document.activeElement) && ['[data-mine]', '[data-there]', '[data-again]'].find((s) => document.activeElement.matches(s));
    // Unter „Läuft“ führt ein Knopf zu dem, was ruht. Sonst fände man es nur über den Filter.
    const resting = status !== 'laeuft' ? [] : ['pausiert', 'abgebrochen'].map((key) => [key, all.filter((f) => statusOf(f) === key).length]).filter(([, n]) => n)
      .map(([key, n]) => html`<button type="button" class="btn" data-rest="${key}">${n} ${key}</button>`);
    const count = Object.keys(active).length;
    const links = html`<nav class="wall-links only-desktop" aria-label="Rund um die Watchlist"><a class="btn btn--quiet" href="#/jahr">Watchlist ${usualYear()}</a><a class="btn btn--quiet" href="#/starts">Kommende Starts</a><a class="btn btn--quiet" href="#/gruppen">Gruppen</a><a class="btn btn--quiet" href="#/neu">Neu für dich</a></nav>`;
    const [emptyTitle, emptyText] = EMPTY[again ? 'wieder' : status];
    render(root, html`
      <h1 class="visually-hidden" tabindex="-1">Sammlung</h1>
      <div class="wall-bar">
        <div class="seg-group" role="group" aria-label="Auswahl">${TABS.map(([key, label]) => html`<button type="button" data-tab-status="${key}" aria-pressed="${key === status}">${label}</button>`)}</div>
        <div class="wall-actions">
          ${status === 'watchlist' && films.length > 1 ? html`<button type="button" class="icon-btn" data-random aria-label="Zufallstipp" title="Zufallstipp"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M3 7h4l10 10h4M3 17h4l3-3M14 10l3-3h4M18 4l3 3-3 3M18 14l3 3-3 3"/></svg></button>` : ''}
          <button type="button" class="icon-btn" data-filter aria-label="${count ? `Sortieren und filtern, ${count} aktiv` : 'Sortieren und filtern'}" title="Sortieren und filtern" aria-pressed="${count > 0}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 6h16M7 12h10M10 18h4"/></svg></button>
        </div>
      </div>
      ${listed ? html`<div class="wall-services ${inTab.length ? '' : 'only-desktop'}">${inTab.length ? html`
        ${streaming?.chosen === false ? html`<a class="btn" href="#/settings/dienste">Meine Dienste wählen</a>`
          : html`<button type="button" class="btn" data-mine aria-pressed="${!!mine}">Nur meine Dienste</button>`}
        ${jellyfin?.connected || there ? html`<button type="button" class="btn" data-there aria-pressed="${!!there}">Auf Jellyfin</button>` : ''}
        ${links}
        ${mine && streaming ? html`<p class="hint">Angaben von ${justWatch}. <a class="text-link" href="#/settings/dienste">Dienste ändern</a></p>` : ''}
        ${mine && streaming?.problem ? html`<div class="alert-box" role="alert">${streaming.problem} Einige Angaben fehlen oder sind älter.</div>` : ''}
        ${jellyfin?.problem ? html`<div class="alert-box" role="alert">${jellyfin.problem} <a class="text-link" href="#/settings/dienste">Meine Dienste</a></div>` : ''}` : links}</div>` : ''}
      ${again || (status === 'gesehen' && all.some(isAgain)) ? html`<div class="wall-services"><button type="button" class="btn" data-again aria-pressed="${again}">Wieder schauen</button></div>` : ''}
      <div data-news></div>
      <p class="visually-hidden" role="status">${films.length === 1 ? '1 Titel' : `${films.length} Titel`}</p>
      ${films.length ? html`<ul class="wall">${films.map((f) => card(f, listed && placesOf(f), again, listed))}</ul>`
        : (mine && !streaming) || (there && !jellyfin) ? html`<p class="meta-label">Ich sehe nach, was wo läuft …</p>`
        : mine && !count && inTab.length ? emptyState({ title: 'Gerade läuft nichts davon', text: 'Von deiner Watchlist gibt es zurzeit nichts bei deinen Diensten.', action: html`<button type="button" class="btn" data-all-films>Alle Titel zeigen</button>` })
        : there && !count && inTab.length ? emptyState({ title: 'Nichts davon auf Jellyfin', text: 'Von deiner Watchlist gibt es dort zurzeit nichts.', action: html`<button type="button" class="btn" data-all-films>Alle Titel zeigen</button>` })
        : count && inTab.length ? emptyState({ title: 'Kein Titel passt', action: html`<button type="button" class="btn" data-clear>Filter zurücksetzen</button>` })
          : emptyState({ title: emptyTitle, text: emptyText })}
      ${resting.length ? html`<div class="wall-rest">${resting}</div>` : ''}`);
    drawNews();
    for (const btn of root.querySelectorAll('[data-rest]')) btn.addEventListener('click', () => { go('', { stand: btn.dataset.rest }); $('[data-filter]', root).focus({ preventScroll: true }); });

    for (const btn of root.querySelectorAll('[data-tab-status]')) {
      btn.addEventListener('click', () => { go(btn.dataset.tabStatus, active); $(`[data-tab-status="${status}"]`, root).focus({ preventScroll: true }); });
    }
    $('[data-random]', root)?.addEventListener('click', () => openTip(films, placesOf));
    if (focused) $(focused, root)?.focus({ preventScroll: true });
    $('[data-mine]', root)?.addEventListener('click', () => { onlyMine = !mine; go(status, active); $('[data-mine]', root)?.focus({ preventScroll: true }); });
    $('[data-there]', root)?.addEventListener('click', () => { onlyJellyfin = !there; go(status, active); });
    $('[data-again]', root)?.addEventListener('click', () => { onlyAgain = !again; go(status, active); });
    $('[data-all-films]', root)?.addEventListener('click', () => { onlyMine = false; onlyJellyfin = false; go(status, active); });
    $('[data-clear]', root)?.addEventListener('click', () => { go(status, {}); $('[data-filter]', root).focus(); });
    $('[data-filter]', root).addEventListener('click', async () => {
      const next = await askFilters({ filters: FILTERS, all, active, sorts: Object.entries(SORTS).map(([key, [label]]) => [key, label]), sort });
      if (!next || signal.aborted) return;
      const { sort: chosen = usual, ...filters } = next;
      localStorage.setItem(sortKey(list), chosen);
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
  if (status === 'watchlist') loadServices();
}
