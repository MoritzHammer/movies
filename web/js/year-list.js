// Watchlist für ein Jahr, etwa „Watchlist 2027“, nach dem Vorbild der Leseliste in der Bibliothek.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { openModal, toast } from '/kit/js/ui.js';
import { filmInfo, filmLink, poster } from './film.js';
import { planPath, planYears } from './plan.js';
import { mountSearch } from './search.js';

const icon = (path) => html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="${path}"/></svg>`;
const same = (a) => (b) => a.kind === b.kind && a.tmdb_id === b.tmdb_id;

/** Im Dezember plant man schon das nächste Jahr. */
export const usualYear = () => planYears()[new Date().getMonth() === 11 ? 1 : 0];

const mark = (f) => {
  if (f.done) return f.rating ? html`<span class="badge badge--mark">${starsText(f.rating)}</span>` : html`<span class="badge badge--done">Gesehen</span>`;
  if (f.season) return html`<span class="badge badge--active">Staffel ${f.season} gesehen</span>`;
  return f.started ? html`<span class="badge badge--active">Läuft</span>` : '';
};

const wall = (films) => html`<ul class="wall">${films.map((f) => html`
  <li><a href="${filmLink(f)}"><span class="visually-hidden">${f.title}</span>${poster(f, 'w342', f.title)}${mark(f)}</a></li>`)}</ul>`;

export async function yearListView({ root, query, signal }) {
  let all = await api.get('/api/year-list', { signal });
  const years = [...new Set([...planYears(), ...all.map((f) => f.list_year)])].sort();
  let year = years.find((y) => `${y}` === query.get('jahr')) ?? usualYear();
  let redrawDialog = null;
  render(root, html`
    <div class="page-head"><h1 class="section-title" data-title></h1>
      <select class="select sort-select" data-year aria-label="Jahr">${years.map((y) => html`<option value="${y}" ${y === year ? 'selected' : ''}>${y}</option>`)}</select></div>
    <div class="stack stack--loose" data-list></div>`);
  const el = $('[data-list]', root);
  const films = () => all.filter((f) => f.list_year === year);

  const reload = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    all = await api.get('/api/year-list', { signal });
    draw();
    redrawDialog?.();
  };

  const add = async () => {
    const listYear = year;
    const modal = openModal({ title: `Watchlist ${listYear}`, body: html`<div class="stack search-dialog"></div>` });
    let stop = () => {};
    modal.done.then(() => { stop(); $('[data-add]', el)?.focus(); });
    // Ohne Antwort fehlen nur die Vorschläge, suchen geht trotzdem.
    const listed = await api.get('/api/watchlist', { signal }).catch(() => []);
    if (!modal.el.isConnected) return;
    const suggestions = listed.filter((f) => !films().some(same(f))).sort((a, b) => (b.priority ?? 0) - (a.priority ?? 0));
    let busy = false;
    /** Der Dialog bleibt offen, damit man gleich mehrere antippen kann. */
    const onPick = async (film, row) => {
      if (busy) return;
      if (all.some((f) => f.list_year === listYear && same(film)(f))) { toast(`„${film.title}“ ist schon dabei.`); return; }
      busy = true;
      try {
        const { watchlist_id: id } = await api.put(planPath(listYear, film));
        toast(`„${film.title}“ steht auf der Watchlist ${listYear}.`, {
          kind: 'ok',
          actionLabel: 'Rückgängig',
          onAction: async () => {
            await api.del(planPath(listYear, film));
            if (id) await api.del(`/api/watchlist/${id}`);
            $('[data-added]', row ?? modal.el)?.remove();
            await reload();
            // Der Knopf der Meldung ist weg, der Fokus soll im Dialog bleiben.
            if (modal.el.isConnected) (row?.isConnected ? row : $('[data-query]', modal.el)).focus();
          },
        });
        const badge = document.createElement('span');
        badge.className = 'badge badge--done';
        badge.dataset.added = '';
        badge.textContent = 'Dabei';
        row?.append(badge);
        await reload();
      } catch (err) {
        if (!signal.aborted) toast(err.message, { kind: 'error' });
      }
      busy = false;
    };
    stop = mountSearch($('.search-dialog', modal.el), { suggestions, hint: 'Von deiner Watchlist', onPick });
    $('[data-query]', modal.el).focus();
  };

  const edit = async () => {
    const modal = openModal({ title: `Watchlist ${year} ändern`, size: 'small', body: html`<div data-edit></div>` });
    const list = $('[data-edit]', modal.el);
    redrawDialog = () => render(list, films().length ? html`<ul class="list">${films().map((f, i) => html`
      <li class="list-row">${poster(f)}
        <span class="grow film-main"><span class="list-row-title">${f.title}</span><span class="meta-label">${filmInfo({ ...f, season: null })}</span></span>
        <button type="button" class="icon-btn" data-remove="${i}" aria-label="${f.title} entfernen" title="Entfernen">${icon('M5 5l14 14M19 5L5 19')}</button></li>`)}</ul>`
      : html`<p class="body-copy">Die Liste ist leer.</p>`);
    list.addEventListener('click', async (e) => {
      const btn = e.target.closest('[data-remove]');
      if (!btn) return;
      const i = Number(btn.dataset.remove);
      const film = films()[i];
      const path = planPath(year, film);
      btn.disabled = true;
      try {
        await api.del(path);
        toast(`„${film.title}“ entfernt.`, { actionLabel: 'Rückgängig', onAction: async () => { await api.post(`${path}/restore`); await reload(); $(`[data-remove="${i}"]`, list)?.focus(); } });
        await reload();
        ($(`[data-remove="${Math.min(i, films().length - 1)}"]`, list) ?? $('[data-close]', modal.el))?.focus();
      } catch (err) {
        btn.disabled = false;
        if (!signal.aborted) toast(err.message, { kind: 'error' });
      }
    });
    redrawDialog();
    await modal.done;
    redrawDialog = null;
    ($('[data-change]', el) ?? $('[data-add]', el))?.focus();
  };

  function draw() {
    const list = films();
    const open = list.filter((f) => !f.done);
    const done = list.filter((f) => f.done);
    $('[data-title]', root).textContent = `Watchlist ${year}`;
    render(el, html`
      ${list.length ? html`<section class="stack stack--tight" aria-label="Fortschritt">
        <p class="body-copy"><strong>${done.length} von ${list.length} gesehen</strong></p>
        <div class="progress" aria-hidden="true"><span data-vars="--value:${(100 * done.length) / list.length}%"></span></div></section>` : ''}
      <div class="row"><button type="button" class="btn" data-add>Titel hinzufügen</button>${list.length ? html`<button type="button" class="btn" data-change>Ändern</button>` : ''}</div>
      ${list.length ? '' : html`<div class="state-box"><h2 class="panel-title">Noch nichts für ${year} geplant</h2><p class="body-copy">Such dir aus, was du ${year} sehen willst. Was du dann einträgst, ist hier abgehakt.</p></div>`}
      ${open.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Noch offen</h2>${wall(open)}</section>` : ''}
      ${done.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Gesehen in ${year}</h2>${wall(done)}</section>` : ''}`);
    $('[data-add]', el).addEventListener('click', add);
    $('[data-change]', el)?.addEventListener('click', edit);
  }

  $('[data-year]', root).addEventListener('change', (e) => {
    year = Number(e.target.value);
    history.replaceState(null, '', `#/jahr?jahr=${year}`);
    draw();
  });
  draw();
}
