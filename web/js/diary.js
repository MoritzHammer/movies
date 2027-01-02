import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { starsText } from '/kit/js/stars.js';
import { dayText, filmInfo, filmLink, isBefore, isDay, poster, today } from './film.js';
import { applyFilters, askFilters, KIND, readFilters, STARS } from './filters.js';
import { yearsOf } from './rated.js';

const VIEW_KEY = 'movies.ansicht';
const format = (iso, options) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', options);
const month = (on) => (isDay(on) ? format(on, { month: 'long', year: 'numeric' }) : on && !isBefore(on) ? `${on}, ohne Tag` : dayText(on));

/** Die Einträge kommen nach Datum sortiert, neueste zuerst. */
function byMonth(entries) {
  const groups = [];
  for (const entry of entries) {
    const name = month(entry.watched_on);
    if (groups.at(-1)?.name !== name) groups.push({ name, entries: [] });
    groups.at(-1).entries.push(entry);
  }
  return groups;
}

const row = (e) => html`
  <li><a class="list-row" href="${filmLink(e)}">
    ${isDay(e.watched_on) ? html`<span class="visually-hidden">${format(e.watched_on, { dateStyle: 'full' })}</span>
    <span class="diary-day" aria-hidden="true"><span class="big-number">${Number(e.watched_on.slice(8))}</span><span class="meta-label">${format(e.watched_on, { weekday: 'short' })}</span></span>` : ''}
    ${poster(e)}
    <span class="grow film-main"><span class="list-row-title">${e.title}</span><span class="meta-label">${filmInfo(e)}</span></span>
    ${starsText(e.rating)}
  </a></li>`;

/** Was am selben Tag in einem früheren Jahr im Tagebuch steht. Es zählt nur das Jahr, das am nächsten liegt. */
function lookBack(entries) {
  const now = today();
  const then = entries.filter((e) => e.watched_on.slice(5) === now.slice(5) && e.watched_on < now);
  const year = then[0]?.watched_on.slice(0, 4);
  return { years: now.slice(0, 4) - year, entries: then.filter((e) => e.watched_on.startsWith(year)) };
}

const memory = ({ years, entries }) => html`
  <section class="stack stack--tight" aria-labelledby="memory-title"><h2 class="shelf-title" id="memory-title">Heute vor ${years === 1 ? 'einem Jahr' : `${years} Jahren`}</h2>
    <ul class="memories">${entries.map((e) => html`<li><a class="memory" href="${filmLink(e)}">${poster(e)}<span class="film-main"><span class="list-row-title">${e.title}</span>${e.season ? html`<span class="meta-label">Staffel ${e.season}</span>` : ''}${starsText(e.rating)}</span></a></li>`)}</ul></section>`;

const card = (e) => html`
  <li><a class="poster-card" href="${filmLink(e)}">
    <span class="visually-hidden">${e.title}${e.season ? `, Staffel ${e.season}` : ''}</span>
    ${poster(e, 'w342')}
    <span class="row row--between"><span class="meta-label">${dayText(e.watched_on, { day: 'numeric', month: 'short', year: 'numeric' })}</span>${starsText(e.rating)}</span>
  </a></li>`;

const UNKNOWN = 'ohne';
const noYear = (e) => !e.watched_on || isBefore(e.watched_on);
const YEAR = { key: 'jahr', label: 'Gesehen im Jahr', options: (all) => [...yearsOf(all).map((y) => [y, y]), ...(all.some(noYear) ? [[UNKNOWN, 'Ohne Datum']] : [])], test: (e, v) => (v === UNKNOWN ? noYear(e) : e.watched_on.startsWith(v)) };
const FILTERS = [YEAR, STARS, KIND];

export async function diaryView({ root, query, signal }) {
  const all = await api.get('/api/diary', { signal });
  let active = readFilters(FILTERS, query);
  const back = lookBack(all);

  const draw = () => {
    const grid = localStorage.getItem(VIEW_KEY) === 'plakate';
    const count = Object.keys(active).length;
    const entries = applyFilters(FILTERS, active, all);
    const year = active.jahr === UNKNOWN ? '' : active.jahr;
    const total = all.length === 1 ? '1 Eintrag' : `${all.length} Einträge`;
    render(root, html`
      <div class="page-head"><h1 class="section-title">Tagebuch</h1><div class="row"><span class="meta-label" role="status">${count ? `${entries.length} von ${total}` : total}</span>${all.length ? html`<a class="btn" href="#/teilen${year ? `?was=jahr/${year}` : ''}">${year ? `${year} teilen` : 'Regale teilen'}</a>` : ''}</div></div>
      ${all.length ? html`<div class="stack stack--loose ${grid ? '' : 'narrow'}">
        ${back.entries.length && !count ? memory(back) : ''}
        <div class="row row--between">
          <div class="seg-group" role="group" aria-label="Ansicht">
            <button type="button" data-view="liste" aria-pressed="${!grid}">Liste</button><button type="button" data-view="plakate" aria-pressed="${grid}">Plakate</button>
          </div>
          <button type="button" class="btn" data-filter>${count ? `Filter (${count})` : 'Filter'}</button>
        </div>
        ${!entries.length ? emptyState({ title: 'Kein Eintrag passt', action: html`<button type="button" class="btn" data-clear>Filter zurücksetzen</button>` })
          : grid ? html`<ul class="poster-grid">${entries.map(card)}</ul>`
            : byMonth(entries).map((group) => html`<section class="stack stack--tight"><h2 class="shelf-title">${group.name}</h2><ul class="list">${group.entries.map(row)}</ul></section>`)}
      </div>` : html`
        ${emptyState({ title: 'Noch nichts eingetragen', text: 'Mit „+ Film“ trägst du ein, was du gesehen hast.', action: html`<a class="btn" href="#/settings/werkzeuge?sec=sec-import">Aus Letterboxd oder IMDb übernehmen</a>` })}`}`);

    for (const btn of root.querySelectorAll('[data-view]')) {
      btn.addEventListener('click', () => { localStorage.setItem(VIEW_KEY, btn.dataset.view); draw(); $(`[data-view="${btn.dataset.view}"]`, root).focus(); });
    }
    const apply = (next) => {
      active = next;
      // Steht in der Adresse, damit Zurück von einem Titel die Auswahl behält.
      history.replaceState(null, '', Object.keys(active).length ? `#/tagebuch?${new URLSearchParams(active)}` : '#/tagebuch');
      draw();
      $('[data-filter]', root).focus();
    };
    $('[data-filter]', root)?.addEventListener('click', async () => { const next = await askFilters({ filters: FILTERS, all, active }); if (next && !signal.aborted) apply(next); });
    $('[data-clear]', root)?.addEventListener('click', () => apply({}));
  };
  draw();
}
