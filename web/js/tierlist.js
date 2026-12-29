// Film-Tierlist nach dem Vorbild der Bibliothek: bewertete Filme eines Jahres in fünf Rängen, frei verschiebbar.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';
import { filmLink, poster } from './film.js';
import { count, ratedTitles, yearsOf } from './rated.js';
import { unratedTitles } from './tidy.js';
import { shareTierlist } from './tierlist-share.js';

// Bester Rang zuerst. Jeder umfasst zwei Stufen, also einen ganzen Stern.
const DEFAULT_NAMES = ['4,5 bis 5 ★', '3,5 bis 4 ★', '2,5 bis 3 ★', '1,5 bis 2 ★', '0,5 bis 1 ★'];
const RANKS = DEFAULT_NAMES.length;
const REMOVED = RANKS; // Die Reihe darunter: Filme, die nicht dabei sein sollen.
const ALL_YEARS = 'alle';

const icon = (path) => html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="${path}"/></svg>`;

/** Fünf Ränge und das Entfernte. Was noch keinen Platz hat, kommt nach seinen Sternen ans Ende des Rangs. */
function arrange(films, { layout, removed }) {
  const rest = new Map(films.map((f) => [f.tmdb_id, f]));
  const take = (id) => { const film = rest.get(id); rest.delete(id); return film; };
  const rows = [...Array.from({ length: RANKS }, (_, i) => layout[i] ?? []), removed].map((ids) => ids.map(take).filter(Boolean));
  for (const film of rest.values()) rows[RANKS - Math.ceil(film.rating / 2)].push(film);
  return rows;
}

export async function tierlistView({ root, query, signal }) {
  const films = (await api.get('/api/diary', { signal })).filter((e) => e.kind === 'film');
  const years = yearsOf(films);
  const asked = query.get('jahr');
  const now = `${new Date().getFullYear()}`;
  const year = asked === ALL_YEARS ? asked : [asked, now].find((y) => years.includes(y)) ?? years[0];
  if (!year) {
    render(root, html`<div class="page-head"><h1 class="section-title">Tierlist</h1></div>
      <div class="state-box"><h2 class="panel-title">Noch keine Filme</h2><p class="body-copy">Sobald du Filme mit Sternen einträgst, stehen sie hier in Rängen.</p></div>`);
    return;
  }
  const seen = year === ALL_YEARS ? films : films.filter((e) => e.watched_on.startsWith(year));
  const rated = ratedTitles(seen).sort((a, b) => b.rating - a.rating || a.title.localeCompare(b.title, 'de'));
  const missing = unratedTitles(seen).length;
  const path = `/api/tierlist/${year === ALL_YEARS ? 0 : year}`;
  let list = await api.get(path, { signal });
  let kept = list; // Was der Server zuletzt angenommen hat.
  let rows = arrange(rated, list);
  let selected = null;

  const names = () => DEFAULT_NAMES.map((name, i) => list.names[i] || name);
  const rowName = (i) => (i === REMOVED ? 'Nicht dabei' : names()[i]);
  const rowOf = (id) => rows.findIndex((row) => row.some((f) => f.tmdb_id === id));

  render(root, html`
    <div class="page-head"><h1 class="section-title">Tierlist</h1>
      <select class="select sort-select" data-year aria-label="Jahr">${years.map((y) => html`<option value="${y}" ${y === year ? 'selected' : ''}>${y}</option>`)}<option value="${ALL_YEARS}" ${year === ALL_YEARS ? 'selected' : ''}>Alle Jahre</option></select></div>
    <div class="stack tier-page">
      ${rated.length ? html`<div class="favorites-head"><p class="body-copy">Antippen und einen Rang wählen, oder ziehen. Deine Sterne bleiben, wie sie sind.</p>
        <div class="favorites-actions"><button type="button" class="icon-btn" data-share aria-label="Tierlist teilen" title="Teilen">${icon('M12 15V4M7 8l5-5 5 5M5 13v7h14v-7')}</button>
          <button type="button" class="icon-btn" data-names aria-label="Ränge umbenennen" title="Ränge umbenennen">${icon('M4 20l1-5L16 4l4 4L9 19zM13 7l4 4')}</button></div></div>
      <div class="tier-board" data-board></div>
      <p class="visually-hidden" role="status" data-status></p>`
        : html`<div class="state-box"><h2 class="panel-title">Noch keine Sterne</h2><p class="body-copy">Hier stehen nur Filme, die du bewertet hast.</p></div>`}
      ${missing ? html`<div><a class="btn" href="#/aufraeumen">${count(missing, 'Film', 'Filme')} ohne Sterne ${missing === 1 ? 'fehlt' : 'fehlen'} hier</a></div>` : ''}
      ${rated.length ? html`<div data-reset-row hidden><button type="button" class="btn" data-reset>Nach Sternen sortieren</button></div><div class="tier-bar" data-bar hidden></div>` : ''}
    </div>`);
  $('[data-year]', root).addEventListener('change', (e) => { location.hash = `#/tierlist?jahr=${e.target.value}`; });
  if (!rated.length) return;
  const board = $('[data-board]', root);
  const bar = $('[data-bar]', root);

  /** Zeigt die Änderung sofort. Nimmt der Server sie nicht an, gilt wieder der letzte Stand. */
  const save = async (next) => {
    list = next;
    rows = arrange(rated, list);
    draw();
    try {
      await api.put(path, { ...next, names: DEFAULT_NAMES.map((_, i) => next.names[i] ?? '') });
      kept = next;
      return true;
    } catch (err) {
      toast(err.message, { kind: 'error' });
      if (list === next) { list = kept; rows = arrange(rated, list); if (!signal.aborted) draw(); }
      return false;
    }
  };

  const focusFilm = (id) => $(`[data-film="${id}"]`, board)?.focus({ preventScroll: true });
  const select = (id) => {
    const before = selected;
    selected = id;
    draw();
    focusFilm(id ?? before);
  };

  /** Setzt den Film in die Reihe to: an die Stelle von target, sonst ans Ende. */
  const move = (id, to, target = null) => {
    selected = null;
    if (id === target) { draw(); return; }
    const next = rows.map((row) => row.map((f) => f.tmdb_id));
    const at = target === null ? -1 : next[to].indexOf(target);
    const from = next[rowOf(id)];
    from.splice(from.indexOf(id), 1);
    next[to].splice(at < 0 ? next[to].length : at, 0, id);
    save({ ...list, layout: next.slice(0, RANKS), removed: next[REMOVED] });
    focusFilm(id);
    $('[data-status]', root).textContent = `„${rated.find((f) => f.tmdb_id === id).title}“: ${rowName(to)}, Platz ${rows[to].findIndex((f) => f.tmdb_id === id) + 1}`;
  };

  const film = (f) => html`<li><button type="button" class="tier-film" data-film="${f.tmdb_id}" draggable="true" aria-pressed="${f.tmdb_id === selected}" aria-label="${f.title}" title="${f.title}">${poster(f, 'w154', f.title)}</button></li>`;

  function draw() {
    render(board, html`${rows.map((row, i) => html`
      <section class="tier-row" data-row="${i}" aria-label="${rowName(i)}">
        <h2 class="tier-name tier-${i}">${rowName(i)}</h2>
        <ul class="tier-films">${row.map(film)}</ul>
      </section>`)}`);
    $('[data-reset-row]', root).hidden = !list.layout.length;
    bar.hidden = selected === null;
    if (bar.hidden) return;
    const picked = rated.find((f) => f.tmdb_id === selected);
    const current = rowOf(selected);
    render(bar, html`
      <div class="tier-bar-head"><p class="list-row-title grow">${picked.title}</p><a class="btn" href="${filmLink(picked)}">Zur Seite</a>
        <button type="button" class="icon-btn" data-cancel aria-label="Auswahl aufheben" title="Auswahl aufheben">${icon('M5 5l14 14M19 5L5 19')}</button></div>
      <div class="tier-targets" role="group" aria-label="Verschieben nach">${rows.map((_, i) => html`<button type="button" class="tier-name tier-${i}" data-to="${i}" ${i === current ? 'disabled' : ''}>${rowName(i)}</button>`)}</div>`);
    $('[data-cancel]', bar).addEventListener('click', () => select(null));
    for (const btn of bar.querySelectorAll('[data-to]')) btn.addEventListener('click', () => move(selected, Number(btn.dataset.to)));
  }
  draw();

  // Einmal am Brett statt an jedem Film, denn die Filme werden nach jeder Änderung neu gezeichnet.
  const hit = (e) => ({ id: Number(e.target.closest('[data-film]')?.dataset.film) || null, row: e.target.closest('[data-row]') });
  board.addEventListener('click', (e) => {
    const { id, row } = hit(e);
    if (selected === null) { if (id) select(id); } else if (id === selected) select(null);
    else if (row) move(selected, Number(row.dataset.row), id);
  });
  root.addEventListener('keydown', (e) => { if (e.key === 'Escape' && selected !== null) select(null); });
  const mark = (row) => {
    for (const el of board.querySelectorAll('.is-over')) if (el !== row) el.classList.remove('is-over');
    row?.classList.add('is-over');
  };
  let dragged = null;
  board.addEventListener('dragstart', (e) => {
    dragged = hit(e).id;
    if (!dragged) return;
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', String(dragged)); // Ohne Inhalt beginnt Firefox kein Ziehen.
  });
  board.addEventListener('dragover', (e) => {
    if (!dragged) return;
    e.preventDefault();
    mark(hit(e).row);
  });
  board.addEventListener('drop', (e) => {
    const { id, row } = hit(e);
    if (!dragged || !row) return;
    e.preventDefault();
    move(dragged, Number(row.dataset.row), id);
    dragged = null; // Der gezogene Film ist neu gezeichnet, dragend kommt dann nicht mehr an.
  });
  board.addEventListener('dragend', () => { dragged = null; mark(null); });

  $('[data-reset]', root).addEventListener('click', async () => {
    const before = list;
    selected = null;
    const saved = save({ ...list, layout: [], removed: [] });
    $('[data-share]', root).focus({ preventScroll: true });
    if (await saved) toast('Wieder nach Sternen sortiert.', { actionLabel: 'Rückgängig', onAction: () => save({ ...before, names: list.names }) });
  });
  $('[data-share]', root).addEventListener('click', () => shareTierlist({
    title: year === ALL_YEARS ? 'Meine Filme' : `Filmjahr ${year}`,
    // Farben vom Brett, dort hat der Browser sie schon ausgerechnet.
    ranks: rows.slice(0, RANKS).map((row, i) => {
      const { backgroundColor, color } = getComputedStyle($(`[data-row="${i}"] .tier-name`, board));
      return { name: rowName(i), films: row, background: backgroundColor, color };
    }),
  }));
  $('[data-names]', root).addEventListener('click', () => {
    const modal = openModal({
      title: 'Ränge umbenennen', size: 'small',
      body: html`<form class="stack">${DEFAULT_NAMES.map((name, i) => html`<div class="field"><label for="tier-name-${i}">Rang ${i + 1}</label><input class="input" id="tier-name-${i}" maxlength="30" autocomplete="off" placeholder="${name}" value="${list.names[i] ?? ''}"></div>`)}
        <p class="hint">Leer heißt: der vorgegebene Name.</p>
        <div class="form-actions"><button class="btn btn--primary">Speichern</button></div></form>`,
    });
    $('form', modal.el).addEventListener('submit', async (e) => {
      e.preventDefault();
      const button = $('button.btn--primary', modal.el);
      button.disabled = true;
      if (await save({ ...list, names: DEFAULT_NAMES.map((_, i) => $(`#tier-name-${i}`, modal.el).value.trim()) })) modal.close();
      else button.disabled = false;
    });
  });
}
