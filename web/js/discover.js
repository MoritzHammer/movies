// Entdecken, nach dem Vorbild der Bibliothek: Überraschungsfilm, Film nach Genre, Verfügbares von der Watchlist und Bestenlisten.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { tag } from './collection.js';
import { addToWatchlist, filmInfo, filmLink, poster } from './film.js';
import { loadJellyfin } from './jellyfin.js';
import { justWatch, loadStreaming } from './streaming.js';

const FIRST = 12; // So viele Plakate stehen ohne „Alle“ da.
const CLOSED_KEY = 'movies.entdecken.zu';
const SOURCES = [['', 'Zufall'], ['liste', 'Bestenlisten'], ['preis', 'Filmpreise'], ['tmdb', 'TMDB']];

// Bleibt beim Zurückgehen und nach dem Schnellmenü stehen, bis die App neu lädt.
const kept = { source: '', genre: '', list: '', all: new Set(), drawn: {} };

function readClosed() {
  try { return new Set(JSON.parse(localStorage.getItem(CLOSED_KEY) || '[]')); } catch { return new Set(); }
}

const section = (id, title, hint, body, closed) => html`
  <section class="panel discover-panel" aria-label="${title}"><details data-section="${id}" ${closed.has(id) ? '' : 'open'}>
    <summary><span class="film-main"><h2 class="shelf-title">${title}</h2><span class="meta-label">${hint}</span></span></summary>
    <div class="discover-body stack">${body}</div></details></section>`;

const wallCard = (film, badge) => html`
  <li><a href="${filmLink(film)}"><span class="visually-hidden">${film.rank ? `Platz ${film.rank}: ` : ''}${film.title}${film.year ? `, ${film.year}` : ''}</span>${poster(film, 'w342', film.title)}
    ${film.rank ? html`<span class="rank" aria-hidden="true">${film.rank}</span>` : ''}${badge}</a></li>`;

/** Plakate, erst die ersten zwölf. key merkt sich, dass alle offen sind. */
function mountWall(el, key, films, badge, intro = '') {
  const draw = () => {
    const shown = kept.all.has(key) ? films : films.slice(0, FIRST);
    render(el, html`${intro}<ul class="wall">${shown.map((f) => wallCard(f, badge(f)))}</ul>
      ${shown.length < films.length ? html`<div><button type="button" class="btn" data-all>Alle ${films.length} anzeigen</button></div>` : ''}`);
    $('[data-all]', el)?.addEventListener('click', () => { kept.all.add(key); draw(); el.querySelectorAll('.wall a')[FIRST].focus(); });
  };
  draw();
}

/** Knopf, der einen Film zieht. path() nennt die Adresse, key den Platz, an dem der Film gemerkt wird. */
function mountDraw(root, key, path, signal) {
  const button = $(`[data-draw="${key}"]`, root);
  const el = $(`[data-drawn="${key}"]`, root);
  const show = () => {
    const film = kept.drawn[key];
    if (!film) return;
    button.textContent = 'Noch einen ziehen';
    render(el, html`<div class="discover-film"><a href="${filmLink(film)}" aria-label="${film.title}">${poster(film, 'w342')}</a>
      <div class="stack stack--tight"><p class="serif-heading">${film.title}</p><p class="meta-label">${[filmInfo(film), film.genres].filter(Boolean).join(' · ')}</p>
        <p class="meta-label">${film.reason}</p>${film.overview ? html`<p class="body-copy discover-text">${film.overview}</p>` : ''}
        <div class="row"><a class="btn" href="${filmLink(film)}">Ansehen</a><button type="button" class="btn" data-later ${film.listed ? 'disabled' : ''}>${film.listed ? 'Auf der Watchlist' : '+ Watchlist'}</button></div></div></div>`);
    $('[data-later]', el).addEventListener('click', async (e) => {
      e.target.disabled = true;
      try {
        await addToWatchlist(film);
        film.listed = true;
        if (kept.drawn[key] === film) show();
      } catch (err) {
        e.target.disabled = false;
        toast(err.message, { kind: 'error' });
      }
    });
  };
  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      const [address, params] = path();
      const last = kept.drawn[key]?.tmdb_id;
      const film = await api.get(`${address}?${new URLSearchParams({ ...params, ...(last && { nicht: last }) })}`, { signal });
      kept.drawn[key] = film;
      show();
    } catch (err) {
      if (!signal.aborted) render(el, html`<div class="alert-box" role="alert">${err.message}</div>`);
    } finally {
      button.disabled = false;
      if (!signal.aborted) button.focus({ preventScroll: true });
    }
  });
  show();
}

/** Nur Vorgemerktes, das noch nicht angefangen ist und bei den eigenen Diensten, IPTV oder Jellyfin läuft. */
async function mountShelf(el, signal) {
  render(el, html`<p class="meta-label" role="status">Ich sehe nach, was wo läuft …</p>`);
  let list, streaming, jellyfin;
  try {
    [list, streaming, jellyfin] = await Promise.all([
      api.get('/api/watchlist', { signal }), loadStreaming(signal),
      loadJellyfin(signal).catch(() => ({ connected: false, titles: new Set() })),
    ]);
  } catch (err) {
    if (!signal.aborted) render(el, html`<div class="alert-box" role="alert">${err.message}</div>`);
    return;
  }
  if (signal.aborted) return;
  const places = (f) => [...(jellyfin.titles.has(`${f.kind}/${f.tmdb_id}`) ? [{ name: 'Jellyfin', logo: null }] : []), ...(streaming.titles.get(`${f.kind}/${f.tmdb_id}`) ?? [])];
  const films = list.filter((f) => !f.started && !f.state && places(f).length);
  const problems = [streaming.problem, jellyfin.problem].filter(Boolean);
  const problem = problems.length ? html`<div class="alert-box" role="alert">${problems.join(' ')} Einige Angaben fehlen oder sind älter.</div>` : '';
  if (films.length) {
    mountWall(el, 'regal', films, (f) => tag({ ...f, watchlist_id: f.id, viewings: [] }, places(f)), html`${problem}<p class="hint">Angaben von ${justWatch}.</p>`);
  } else if (!streaming.chosen && !jellyfin.connected) {
    render(el, html`<p class="body-copy">Wähle deine Streamingdienste, dann steht hier, was von deiner Watchlist gerade läuft.</p><div><a class="btn" href="#/dienste">Meine Dienste wählen</a></div>`);
  } else {
    render(el, html`${problem}<p class="body-copy">${list.length ? 'Von deiner Watchlist läuft gerade nichts bei deinen Diensten.' : 'Deine Watchlist ist noch leer.'}</p>`);
  }
}

const listBadge = (f) => (f.seen || f.watchlist ? tag({ ...f, viewings: f.seen ? [f] : [], watchlist_id: f.watchlist && !f.seen ? 1 : null }) : '');

function mountLists(root, lists, signal) {
  const el = $('[data-list-body]', root);
  let latest = 0;
  const open = async (id) => {
    const mine = ++latest;
    kept.list = id;
    for (const btn of root.querySelectorAll('[data-list]')) btn.setAttribute('aria-pressed', String(btn.dataset.list === id));
    render(el, html`<p class="meta-label" role="status">Lade Liste …</p>`);
    try {
      const list = await api.get(`/api/discover/lists/${id}`, { signal });
      if (signal.aborted || mine !== latest) return;
      const seen = list.entries.filter((f) => f.seen).length;
      mountWall(el, id, list.entries, listBadge, html`
        <div class="film-main"><h3 class="panel-title">${list.title}</h3><p class="meta-label">${seen} von ${list.entries.length} gesehen</p>
          <p class="meta-label">Quelle: <a class="text-link" href="${list.url}" target="_blank" rel="noopener">${list.source}</a></p></div>
        ${list.problem ? html`<div class="alert-box" role="alert">${list.problem} Bis dahin fehlen einige Plakate.</div>` : ''}`);
    } catch (err) {
      if (signal.aborted || mine !== latest) return;
      render(el, html`<div class="alert-box" role="alert"><span>${err.message}</span><button type="button" class="btn" data-retry>Erneut versuchen</button></div>`);
      $('[data-retry]', el).addEventListener('click', () => open(id));
    }
  };
  for (const btn of root.querySelectorAll('[data-list]')) btn.addEventListener('click', () => open(btn.dataset.list));
  return open(lists.some((l) => l.id === kept.list) ? kept.list : lists[0].id);
}

export async function discoverView({ root, signal }) {
  const { lists, genres } = await api.get('/api/discover', { signal });
  const closed = readClosed();
  render(root, html`
    <div class="page-head"><h1 class="section-title" tabindex="-1">Entdecken</h1></div>
    <div class="stack">
      ${section('ueberraschung', 'Überraschungsfilm', 'Ein guter Film, der dir noch fehlt', html`
        <div class="discover-bar"><select class="select" data-source aria-label="Woher">${SOURCES.map(([key, label]) => html`<option value="${key}" ${key === kept.source ? 'selected' : ''}>${label}</option>`)}</select>
          <button type="button" class="btn btn--primary" data-draw="ueberraschung">Film ziehen</button></div><div data-drawn="ueberraschung" aria-live="polite"></div>`, closed)}
      ${section('genre', 'Nach Genre', 'Ein zufälliger Film aus deinem Genre', html`
        <div class="discover-bar"><select class="select" data-genre aria-label="Genre">${genres.map((g) => html`<option value="${g.id}" ${String(g.id) === kept.genre ? 'selected' : ''}>${g.name}</option>`)}</select>
          <button type="button" class="btn" data-draw="genre">Film ziehen</button></div><div data-drawn="genre" aria-live="polite"></div>`, closed)}
      ${section('regal', 'Aus deinem Regal', 'Von deiner Watchlist, gerade verfügbar', html`<div class="stack" data-shelf></div>`, closed)}
      ${section('listen', 'Bestenlisten', 'Die besten Filme und was du davon kennst', html`
        <div class="discover-bar" role="group" aria-label="Bestenliste">${lists.map((l) => html`<button type="button" class="btn" data-list="${l.id}" aria-pressed="false">${l.label}</button>`)}</div>
        <div class="stack" data-list-body></div>`, closed)}
    </div>`);

  for (const el of root.querySelectorAll('[data-section]')) {
    el.addEventListener('toggle', () => {
      if (el.open) closed.delete(el.dataset.section); else closed.add(el.dataset.section);
      localStorage.setItem(CLOSED_KEY, JSON.stringify([...closed]));
    });
  }
  const source = $('[data-source]', root);
  const genre = $('[data-genre]', root);
  mountDraw(root, 'ueberraschung', () => { kept.source = source.value; return ['/api/discover/surprise', { quelle: source.value }]; }, signal);
  mountDraw(root, 'genre', () => { kept.genre = genre.value; return [`/api/discover/genres/${genre.value}`, {}]; }, signal);
  await Promise.all([mountShelf($('[data-shelf]', root), signal), mountLists(root, lists, signal)]);
}
