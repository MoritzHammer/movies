// Entdecken, nach dem Vorbild der Bibliothek: Neues zu Gesehenem, Bewertungen von Letterboxd, Überraschungsfilm, auf Wunsch nach Genre, Verfügbares von der Watchlist und Bestenlisten.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { tag } from './collection.js';
import { addToWatchlist, filmInfo, filmLink, poster } from './film.js';
import { freshPart, freshTitles } from './news.js';
import { mountFind } from './start-round.js';
import { justWatch, loadShelf } from './streaming.js';
import { stars } from './rated.js';
import { mountYears, yearsText } from './years.js';

const FIRST = 12; // So viele Plakate stehen ohne „Alle“ da.
const FIRST_NEW = 6; // Bei „Neu für dich“ weniger, darunter steht noch Text.
const CLOSED_KEY = 'movies.entdecken.zu';
const SOURCES = [['', 'Zufall'], ['liste', 'Bestenlisten'], ['preis', 'Filmpreise'], ['tmdb', 'TMDB']];

// Bleibt beim Zurückgehen und nach dem Schnellmenü stehen, bis die App neu lädt.
const kept = { source: '', list: '', all: new Set(), drawn: null, years: { von: null, bis: null } };

function readClosed() {
  try { return new Set(JSON.parse(localStorage.getItem(CLOSED_KEY) || '[]')); } catch { return new Set(); }
}

const section = (id, title, hint, body, closed) => html`
  <section class="panel discover-panel" aria-label="${title}"><details data-section="${id}" ${closed.has(id) ? '' : 'open'}>
    <summary><span class="film-main"><h2 class="shelf-title">${title}</h2><span class="meta-label">${hint}</span></span></summary>
    <div class="discover-body stack">${body}</div></details></section>`;

const wallCard = (film, badge) => html`
  <li><a href="${filmLink(film)}"><span class="visually-hidden">${film.rank ? `Platz ${film.rank}: ` : ''}${film.title}${film.year ? `, ${film.year}` : ''}</span>${poster(film, 'w342')}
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

/** Knopf, der einen Film zieht. path() nennt die Adresse. */
function mountDraw(root, path, signal) {
  const button = $('[data-draw]', root);
  const el = $('[data-drawn]', root);
  const show = () => {
    const film = kept.drawn;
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
        if (kept.drawn === film) show();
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
      const last = kept.drawn?.tmdb_id;
      const film = await api.get(`${address}?${new URLSearchParams({ ...params, ...(last && { nicht: last }) })}`, { signal });
      kept.drawn = film;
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

const newCard = (f) => html`
  <li><a href="${filmLink(f)}">${poster(f, 'w342')}<span class="fresh-text"><strong>${f.title}</strong><span class="meta-label">${freshPart(f)}</span>
    <span class="meta-label">seit ${new Date(`${f.air_date}T12:00`).toLocaleDateString('de-DE', { month: 'short', year: 'numeric' })}</span></span></a></li>`;

/** Neue Staffeln gesehener Serien und neue Teile gesehener Filmreihen. Ausblenden geht auf der Seite „Neu für dich“. */
async function mountNew(el, signal) {
  render(el, html`<p class="meta-label discover-wait" role="status">Ich sehe nach, was neu ist …</p>`);
  let found;
  try {
    found = freshTitles(await api.get('/api/discover/new', { signal }));
  } catch (err) {
    if (!signal.aborted) render(el, html`<div class="alert-box" role="alert">${err.message}</div>`);
    return;
  }
  if (signal.aborted) return;
  const draw = () => {
    const shown = kept.all.has('neu') ? found : found.slice(0, FIRST_NEW);
    render(el, found.length ? html`<ul class="wall">${shown.map(newCard)}</ul>
      <div class="row">${shown.length < found.length ? html`<button type="button" class="btn" data-all>Alle ${found.length} anzeigen</button>` : ''}<a class="btn btn--quiet" href="#/neu">Als Liste</a></div>`
      : html`<p class="body-copy">Gerade nichts Neues. Hier erscheinen neue Staffeln deiner Serien und neue Teile deiner Filmreihen.</p><div><a class="btn btn--quiet" href="#/starts">Kommende Starts</a></div>`);
    $('[data-all]', el)?.addEventListener('click', () => { kept.all.add('neu'); draw(); el.querySelectorAll('.wall a')[FIRST_NEW].focus(); });
  };
  draw();
}

const myPart = (f) => (f.rating ? `Du ${stars(f.rating)} ★` : f.seen ? 'Schon gesehen' : f.watchlist ? 'Auf der Watchlist' : '');

const ratedCard = (f) => html`
  <li><a href="${filmLink(f)}">${poster(f, 'w342')}<span class="fresh-text"><strong>${f.title}</strong>
    ${f.by.map((by) => html`<span><span class="visually-hidden">Bewertung von </span>${by.name} <b class="by-stars">${stars(by.rating)} ★</b></span>`)}
    ${myPart(f) && html`<span class="meta-label">${myPart(f)}</span>`}
    <span class="meta-label">${new Date(`${f.by[0].day}T12:00`).toLocaleDateString('de-DE', { day: 'numeric', month: 'short' })}</span></span></a></li>`;

/** Was die Leute, denen man bei Letterboxd folgt, zuletzt bewertet haben. */
async function mountPeople(el, signal) {
  render(el, html`<p class="meta-label discover-wait" role="status">Ich sehe nach, was sie bewertet haben …</p>`);
  let found;
  try {
    found = await api.get('/api/discover/people', { signal });
  } catch (err) {
    if (!signal.aborted) render(el, html`<div class="alert-box" role="alert">${err.message}</div>`);
    return;
  }
  if (signal.aborted) return;
  const { people, films, problem } = found;
  const manage = (label) => html`<a class="btn btn--quiet" href="#/settings/werkzeuge?sec=sec-letterboxd-leute">${label}</a>`;
  const draw = () => {
    const shown = kept.all.has('leute') ? films : films.slice(0, FIRST_NEW);
    render(el, films.length ? html`${problem ? html`<div class="alert-box" role="alert">${problem} Bis dahin fehlen einige Plakate.</div>` : ''}<ul class="wall">${shown.map(ratedCard)}</ul>
      <div class="row">${shown.length < films.length ? html`<button type="button" class="btn" data-all>Alle ${films.length} anzeigen</button>` : ''}${manage('Leute verwalten')}</div>`
      : html`<p class="body-copy">${people ? 'Von deinen Leuten gibt es dort gerade keine Bewertungen.' : 'Trag einmal ein, wem du bei Letterboxd folgst, dann stehen ihre Bewertungen hier.'}</p><div>${manage(people ? 'Leute verwalten' : 'Leute eintragen')}</div>`);
    $('[data-all]', el)?.addEventListener('click', () => { kept.all.add('leute'); draw(); el.querySelectorAll('.wall a')[FIRST_NEW].focus(); });
  };
  draw();
}

/** Nur Vorgemerktes, das noch nicht angefangen ist und bei den eigenen Diensten, IPTV oder Jellyfin läuft. */
async function mountShelf(el, signal) {
  render(el, html`<p class="meta-label discover-wait" role="status">Ich sehe nach, was wo läuft …</p>`);
  let shelf;
  try {
    shelf = await loadShelf(signal);
  } catch (err) {
    if (!signal.aborted) render(el, html`<div class="alert-box" role="alert">${err.message}</div>`);
    return;
  }
  if (signal.aborted) return;
  const { list, films, places, chosen } = shelf;
  const problem = shelf.problem ? html`<div class="alert-box" role="alert">${shelf.problem}</div>` : '';
  if (films.length) {
    mountWall(el, 'regal', films, (f) => tag({ ...f, watchlist_id: f.id, viewings: [] }, places(f)), html`${problem}<p class="hint">Angaben von ${justWatch}.</p>`);
  } else if (!chosen) {
    render(el, html`<p class="body-copy">Wähle deine Streamingdienste, dann steht hier, was von deiner Watchlist gerade läuft.</p><div><a class="btn" href="#/settings/dienste">Meine Dienste wählen</a></div>`);
  } else {
    render(el, html`${problem}<p class="body-copy">${list.length ? 'Von deiner Watchlist läuft gerade nichts bei deinen Diensten.' : 'Deine Watchlist ist noch leer.'}</p>`);
  }
}

const listBadge = (f) => (f.seen || f.watchlist ? tag({ ...f, viewings: f.seen ? [f] : [], watchlist_id: f.watchlist && !f.seen ? 1 : null }) : '');

function mountLists(root, { lists, oldest }, signal) {
  const el = $('[data-list-body]', root);
  let latest = 0;
  const open = async (id) => {
    const mine = ++latest;
    // Beim Filtern bleibt die alte Auswahl stehen, bis die neue da ist, sonst springt die Seite.
    const same = kept.list === id && $('.panel-title', el);
    kept.list = id;
    for (const btn of root.querySelectorAll('[data-list]')) btn.setAttribute('aria-pressed', String(btn.dataset.list === id));
    if (!same) render(el, html`<p class="meta-label" role="status">Lade Liste …</p>`);
    try {
      const limits = new URLSearchParams(Object.entries(kept.years).filter(([, year]) => year)).toString();
      const list = await api.get(`/api/discover/lists/${id}${limits && `?${limits}`}`, { signal });
      if (signal.aborted || mine !== latest) return;
      const years = yearsText(kept.years);
      const seen = list.entries.filter((f) => f.seen).length;
      mountWall(el, id, list.entries, listBadge, html`
        <div class="film-main"><h3 class="panel-title">${list.title}</h3><p class="meta-label" role="status">${list.entries.length ? `${seen} von ${list.entries.length} gesehen` : 'Kein Film'}${years && `, ${years}`}${years && list.award ? ' (Jahr der Verleihung)' : ''}</p>
          <p class="meta-label">Quelle: <a class="text-link" href="${list.url}" target="_blank" rel="noopener">${list.source}</a></p></div>
        ${list.problem ? html`<div class="alert-box" role="alert">${list.problem} Bis dahin fehlen einige Plakate.</div>` : ''}
        ${list.entries.length ? '' : html`<p class="body-copy">${id === 'tmdb' ? 'Bei TMDB hat aus dieser Zeit noch kein Film genug Stimmen.' : 'Diese Liste ist fest und hat aus dieser Zeit keinen Film. Unter „TMDB“ stehen auch neue Filme.'}</p>`}`);
    } catch (err) {
      if (signal.aborted || mine !== latest) return;
      render(el, html`<div class="alert-box" role="alert"><span>${err.message}</span><button type="button" class="btn" data-retry>Erneut versuchen</button></div>`);
      $('[data-retry]', el).addEventListener('click', () => open(id));
    }
  };
  for (const btn of root.querySelectorAll('[data-list]')) btn.addEventListener('click', () => open(btn.dataset.list));
  mountYears($('[data-years]', root), { oldest, picked: kept.years, onChange: (years) => { kept.years = years; open(kept.list); } });
  return open(lists.some((l) => l.id === kept.list) ? kept.list : lists[0].id);
}

export async function discoverView({ root, signal }) {
  const { lists, oldest, genres } = await api.get('/api/discover', { signal });
  const closed = readClosed();
  const option = ([key, label]) => html`<option value="${key}" ${key === kept.source ? 'selected' : ''}>${label}</option>`;
  render(root, html`
    <div class="page-head"><h1 class="section-title" tabindex="-1">Entdecken</h1></div>
    <div class="stack">
      <section class="tonight-stage" aria-labelledby="tonight-stage-title"><h2 class="section-title" id="tonight-stage-title">Was schauen wir heute?</h2>
        <p class="body-copy">Wähle Genres und wische durch Vorschläge, zuerst von deiner Watchlist.</p>
        <div class="row"><button type="button" class="btn" data-find="film">Finde Film</button><button type="button" class="btn" data-find="serie">Finde Serie</button></div>
        <div class="row"><a class="btn btn--quiet" href="#/heute">Drei Tipps nach Zeit</a><a class="btn btn--quiet" href="#/gruppen">Mit anderen suchen</a></div></section>
      ${section('neu', 'Neu für dich', 'Neue Staffeln und Filme zu dem, was du kennst', html`<div class="stack" data-new></div>`, closed)}
      ${section('leute', 'Von Letterboxd', 'Was die Leute bewerten, denen du folgst', html`<div class="stack" data-people></div>`, closed)}
      ${section('ueberraschung', 'Überraschungsfilm', 'Ein guter Film, der dir noch fehlt', html`
        <div class="discover-bar"><select class="select" data-source aria-label="Woher">${SOURCES.map(option)}<optgroup label="Nach Genre">${genres.map((g) => option([`genre:${g.id}`, g.name]))}</optgroup></select>
          <button type="button" class="btn btn--primary" data-draw>Film ziehen</button></div><div data-drawn aria-live="polite"></div>`, closed)}
      ${section('regal', 'Aus deinem Regal', 'Von deiner Watchlist, gerade verfügbar', html`<div class="stack" data-shelf></div>`, closed)}
      ${section('listen', 'Bestenlisten', 'Die besten Filme und was du davon kennst', html`
        <div class="discover-bar" role="group" aria-label="Bestenliste">${lists.map((l) => html`<button type="button" class="btn" data-list="${l.id}" aria-pressed="false">${l.label}</button>`)}</div>
        <div class="years" role="group" aria-label="Jahre" data-years></div>
        <div class="stack" data-list-body></div>`, closed)}
    </div>`);

  for (const el of root.querySelectorAll('[data-section]')) {
    el.addEventListener('toggle', () => {
      if (el.open) closed.delete(el.dataset.section); else closed.add(el.dataset.section);
      localStorage.setItem(CLOSED_KEY, JSON.stringify([...closed]));
    });
  }
  mountFind(root, {});
  const source = $('[data-source]', root);
  mountDraw(root, () => {
    kept.source = source.value;
    const [, genre] = source.value.split(':');
    return genre ? [`/api/discover/genres/${genre}`, {}] : ['/api/discover/surprise', { quelle: source.value }];
  }, signal);
  await Promise.all([mountNew($('[data-new]', root), signal), mountPeople($('[data-people]', root), signal), mountShelf($('[data-shelf]', root), signal), mountLists(root, { lists, oldest }, signal)]);
}
