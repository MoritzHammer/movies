import { api } from '/kit/js/api.js';
import { html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { filmInfo, filmLink, poster } from './film.js';

const format = (iso, options) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', options);
const month = (iso) => format(iso, { month: 'long', year: 'numeric' });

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
    <span class="visually-hidden">${format(e.watched_on, { dateStyle: 'full' })}</span>
    <span class="diary-day" aria-hidden="true"><span class="big-number">${Number(e.watched_on.slice(8))}</span><span class="meta-label">${format(e.watched_on, { weekday: 'short' })}</span></span>
    ${poster(e)}
    <span class="grow film-main"><span class="list-row-title">${e.title}</span><span class="meta-label">${filmInfo(e)}</span></span>
    ${starsText(e.rating)}
  </a></li>`;

export async function diaryView({ root, signal }) {
  const entries = await api.get('/api/diary', { signal });
  render(root, html`
    <div class="page-head"><h1 class="section-title">Tagebuch</h1><span class="meta-label">${entries.length === 1 ? '1 Eintrag' : `${entries.length} Einträge`}</span></div>
    ${entries.length ? html`<div class="stack stack--loose">${byMonth(entries).map((group) => html`
      <section class="stack stack--tight"><h2 class="shelf-title">${group.name}</h2><ul class="list">${group.entries.map(row)}</ul></section>`)}</div>` : html`
      <div class="state-box"><h2 class="panel-title">Noch nichts eingetragen</h2><p class="body-copy">Mit „+ Film“ trägst du ein, was du gesehen hast.</p></div>`}`);
}
