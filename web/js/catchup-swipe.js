// Nachtragen durch Wischen wie bei „Finde Film“: bekannte Titel in zufälliger Reihenfolge, rechts heißt gesehen, links nicht.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { mountStars } from '/kit/js/stars.js';
import { openModal, toast } from '/kit/js/ui.js';
import { filmLink, poster, seenText, yearOptions } from './film.js';
import { count } from './rated.js';
import { bindSwipe, check, cross, undo } from './swipe.js';

export const MODES = [['', 'Plakate'], ['wischen', 'Wischen']];
const KINDS = [['film', 'Filme'], ['serie', 'Serien']];
const FEW = 5; // Sind nur noch so viele übrig, kommen neue dazu.
const ENOUGH = 30; // Aus so vielen wird gemischt.

/** Adresse der Ansicht. Was wie am Anfang steht, fehlt darin. */
export const catchupLink = ({ art, ...rest }) => {
  const query = new URLSearchParams(Object.entries({ ...rest, art: art === 'serie' && art }).filter(([, v]) => v));
  return `#/nachtragen${query.size ? `?${query}` : ''}`;
};

const shuffled = (list) => list.map((film) => [Math.random(), film]).sort((a, b) => a[0] - b[0]).map(([, film]) => film);

/** Fragt, bis wohin eine Serie gesehen ist: 0 heißt ganz, null heißt abgebrochen. Bei einer Staffel ohne Frage. */
async function askSeason(film) {
  let seasons = 0;
  try { ({ seasons } = await api.get(`/api/titles/serie/${film.tmdb_id}`)); } catch { toast('Die Staffeln lassen sich gerade nicht laden. Es gilt die ganze Serie.', { kind: 'error' }); }
  if (!(seasons > 1)) return 0;
  const modal = openModal({
    title: film.title, size: 'small', focus: '#through',
    body: html`<form class="stack"><div class="field"><label for="through">Bis wohin gesehen?</label><select class="select" id="through"><option value="0">Ganze Serie</option>${Array.from({ length: seasons - 1 }, (_, i) => html`<option value="${i + 1}">Bis Staffel ${i + 1}</option>`)}</select></div>
      <div class="form-actions"><button type="submit" class="btn btn--primary">Eintragen</button></div></form>`,
  });
  $('form', modal.el).addEventListener('submit', (e) => { e.preventDefault(); modal.close(Number($('#through', modal.el).value)); });
  return modal.done;
}

export async function catchupSwipe({ root, query, signal }) {
  let year = /^-?\d{4}$/.test(query.get('jahr') ?? '') ? query.get('jahr') : '';
  let kind = query.get('art') === 'serie' ? 'serie' : 'film';
  let keep = query.get('merken') === '1'; // Nicht Gesehenes kommt auf die Watchlist.
  let cards = [];
  let page = 0; // Zuletzt geladene Seite
  let more = true;
  let fetching = null;
  let turn = 0; // Zählt hoch, wenn Filme und Serien wechseln. Spätes von vorher gilt dann nicht mehr.
  let known = new Set();
  let past = []; // Für „Einen zurück“: Titel, Antwort und wie man sie zurücknimmt.
  let entered = 0;
  let queue = Promise.resolve();

  render(root, html`
    <div class="page-head"><h1 class="section-title" tabindex="-1">Nachtragen</h1><span class="meta-label" role="status" data-count></span></div>
    <div class="stack catchup">
      <div class="row">
        <div class="seg-group" role="group" aria-label="Wie nachtragen?">${MODES.map(([key, label]) => html`<button type="button" data-mode="${key}" aria-pressed="${Boolean(key)}">${label}</button>`)}</div>
        <div class="seg-group" role="group" aria-label="Filme oder Serien">${KINDS.map(([key, label]) => html`<button type="button" data-kind="${key}" aria-pressed="${key === kind}">${label}</button>`)}</div>
      </div>
      <details class="fold catchup-fold" ${year ? '' : 'open'}><summary class="fold-head"><span data-chosen></span></summary><div class="fold-body catchup-options">
        <div class="field"><label for="catchup-year">Wann gesehen?</label><select class="select" id="catchup-year"><option value="">Weiß ich nicht mehr</option>${yearOptions(year)}</select></div>
        <label class="checkbox-row"><input type="checkbox" data-keep ${keep ? html`checked` : ''}><span>Nicht Gesehenes auf die Watchlist</span></label>
      </div></details>
      <div data-cards></div>
    </div>`);
  const stage = $('[data-cards]', root);
  const fold = $('details', root);
  const drawChosen = () => { $('[data-chosen]', root).textContent = `${year ? seenText(year) : 'Gesehen, weiß nicht mehr wann'}${keep ? ', sonst Watchlist' : ''}`; };
  drawChosen();
  const drawCount = () => { $('[data-count]', root).textContent = entered ? `${count(entered, 'Titel', 'Titel')} eingetragen` : ''; };

  /** Holt Titel nach, die weder gesehen noch beantwortet sind. */
  const fetchMore = () => {
    const mine = turn;
    fetching ??= (async () => {
      const found = [];
      while (more && found.length < ENOUGH) {
        const result = await api.get(`/api/catchup?${new URLSearchParams({ kind, page: page + 1 })}`, { signal });
        if (mine !== turn) return;
        page += 1;
        more = result.more;
        found.push(...result.entries.filter((f) => !f.seen && !f.not_seen && !known.has(f.tmdb_id)));
      }
      for (const f of found) known.add(f.tmdb_id);
      cards.push(...shuffled(found));
    })().finally(() => { if (mine === turn) fetching = null; });
    return fetching;
  };

  /** Speichert der Reihe nach. Klappt es nicht, kommt der Titel gleich noch einmal. */
  const answer = (film, { seen, rating = null, through = 0 }) => {
    const entry = { film, seen, undo: [] };
    const on = year;
    const list = keep && !film.watchlist;
    past.push(entry);
    if (seen) entered += 1;
    queue = queue.then(async () => {
      const { tmdb_id } = film;
      if (!seen) {
        await api.put('/api/catchup/not-seen', { kind: film.kind, tmdb_id, not_seen: true });
        entry.undo.push(() => api.put('/api/catchup/not-seen', { kind: film.kind, tmdb_id, not_seen: false }));
        if (!list) return;
        const { id } = await api.post('/api/watchlist', { kind: film.kind, tmdb_id });
        entry.undo.push(() => api.del(`/api/watchlist/${id}`));
        return;
      }
      const saved = through ? await api.post('/api/catchup/seasons', { tmdb_id, through, watched_on: on, rating }) : await api.post('/api/diary', { kind: film.kind, tmdb_id, watched_on: on, rating });
      for (const id of saved.ids ?? [saved.id]) entry.undo.push(() => api.del(`/api/diary/${id}`));
      if (saved.watchlist_id) entry.undo.push(() => api.post(`/api/watchlist/${saved.watchlist_id}/restore`));
    }).catch((err) => {
      if (signal.aborted) return;
      toast(`„${film.title}“: ${err.message}`, { kind: 'error' });
      // Halb Gespeichertes, also „Nein“ ohne Watchlist, lässt sich weiter zurücknehmen.
      if (entry.undo.length || !past.includes(entry)) return;
      past = past.filter((p) => p !== entry);
      if (seen) entered -= 1;
      drawCount();
      if (film.kind === kind) { cards.splice(1, 0, film); if (cards.length === 1) draw(); }
    });
  };
  const back = () => {
    const last = past.pop();
    if (!last) return;
    if (last.seen) entered -= 1;
    queue = queue.then(async () => { for (const step of last.undo) await step(); }).catch((err) => { if (!signal.aborted) toast(`„${last.film.title}“: ${err.message}`, { kind: 'error' }); });
    cards.unshift(last.film);
    draw();
    $('[data-vote="yes"]', stage).focus({ preventScroll: true });
  };

  function draw() {
    drawCount();
    const [film, next] = cards;
    if (!film) {
      render(stage, emptyState({ title: 'Alles durch', text: 'Mehr Bekanntes gibt es hier nicht. Den Rest findest du bei „Plakate“ über die Suche.',
        action: html`<div class="row">${past.length ? html`<button type="button" class="btn" data-back>Einen zurück</button>` : ''}<button type="button" class="btn" data-again>Alles mit „Nein“ noch einmal zeigen</button></div>` }));
      $('[data-back]', stage)?.addEventListener('click', back);
      $('[data-again]', stage).addEventListener('click', async () => {
        await queue;
        try { await api.del(`/api/catchup/not-seen?${new URLSearchParams({ kind })}`); } catch (err) { toast(err.message, { kind: 'error' }); return; }
        start();
      });
      return;
    }
    render(stage, html`<div class="swipe catchup-swipe" data-swipe>
      <article class="swipe-card" aria-label="${film.title}">${poster(film, 'w500')}
        <div class="swipe-text"><h2 class="serif-heading"><a href="${filmLink(film)}" draggable="false">${film.title}</a></h2>
          <p class="meta-label">${[film.kind === 'serie' && 'Serie', film.year, film.watchlist && 'Auf deiner Watchlist'].filter(Boolean).join(' · ')}</p></div></article>
      <div class="swipe-actions"><div class="swipe-stars"><div data-stars title="Gesehen, gleich mit Sternen"></div></div>
        <button type="button" class="btn" data-vote="no">${cross}Nein</button><button type="button" class="btn swipe-back" data-back ${past.length ? '' : 'disabled'} aria-label="Einen zurück" title="Einen zurück">${undo}</button><button type="button" class="btn btn--primary" data-vote="yes">${check}Gesehen</button></div>
    </div>`);
    if (next?.poster) new Image().src = `https://image.tmdb.org/t/p/w500${next.poster}`;
    const card = $('.swipe-card', stage);
    card.querySelector('img')?.setAttribute('draggable', 'false');
    let decided = false;
    const decide = async (seen, rating = null) => {
      if (decided) return;
      decided = true;
      const side = ['[data-vote="yes"]', '[data-vote="no"]', '[data-star]'].find((s) => document.activeElement?.matches(s));
      const asks = seen && film.kind === 'serie';
      if (asks) for (const name of ['--x', '--turn']) card.style.removeProperty(name); // Während der Frage liegt die Karte wieder gerade.
      const through = asks ? await askSeason(film) : 0;
      if (signal.aborted || !card.isConnected) return;
      if (through === null) { draw(); return; }
      answer(film, { seen, rating, through });
      fold.open = false; // Ab jetzt zählt der Platz für die Karte.
      card.classList.add(seen ? 'is-yes' : 'is-no');
      if (!matchMedia('(prefers-reduced-motion: reduce)').matches) await new Promise((done) => { setTimeout(done, 180); });
      if (signal.aborted || !card.isConnected) return;
      cards.shift();
      if (cards.length <= FEW && more) {
        const fetched = fetchMore();
        if (cards.length) fetched.catch(() => {}); // Kommt beim nächsten Titel noch einmal dran.
        else { await show(fetched); return; }
      }
      draw();
      if (side) $(side, stage)?.focus({ preventScroll: true });
    };
    for (const btn of stage.querySelectorAll('[data-vote]')) btn.addEventListener('click', () => decide(btn.dataset.vote === 'yes'));
    $('[data-back]', stage).addEventListener('click', () => { if (!decided) back(); });
    mountStars($('[data-stars]', stage), { onChange: (rating) => decide(true, rating) });
    bindSwipe($('[data-swipe]', stage), { card, decide, busy: () => decided });
  }

  const show = async (loading) => {
    const mine = turn;
    render(stage, html`<p class="body-copy" role="status">Lädt …</p>`);
    try {
      await loading;
      if (mine === turn && !signal.aborted) draw();
    } catch (err) {
      if (mine !== turn || signal.aborted) return;
      render(stage, html`<div class="alert-box" role="alert"><span>${err.message}</span><button type="button" class="btn" data-retry>Erneut versuchen</button></div>`);
      $('[data-retry]', stage).addEventListener('click', () => show(fetchMore()));
    }
  };
  const start = () => {
    turn += 1;
    [cards, page, more, fetching, known, past] = [[], 0, true, null, new Set(), []];
    return show(fetchMore());
  };

  const address = (so = 'wischen') => catchupLink({ so, jahr: year, art: kind, merken: so && keep && '1' });
  const remember = () => { history.replaceState(null, '', address()); drawChosen(); };
  $('[data-mode=""]', root).addEventListener('click', async () => { await queue; location.replace(address('')); });
  $('#catchup-year', root).addEventListener('change', (e) => { year = e.target.value; remember(); });
  $('[data-keep]', root).addEventListener('change', (e) => { keep = e.target.checked; remember(); });
  for (const btn of root.querySelectorAll('[data-kind]')) {
    btn.addEventListener('click', async () => {
      if (kind === btn.dataset.kind) return;
      kind = btn.dataset.kind;
      for (const other of root.querySelectorAll('[data-kind]')) other.setAttribute('aria-pressed', String(other === btn));
      remember();
      await queue;
      start();
    });
  }
  await start();
}
