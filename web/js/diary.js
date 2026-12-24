import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { openModal } from '/kit/js/ui.js';
import { filmInfo, filmLink, poster } from './film.js';
import { mountNewsHint } from './news.js';

const VIEW_KEY = 'movies.ansicht';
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

const card = (e) => html`
  <li><a class="poster-card" href="${filmLink(e)}">
    <span class="visually-hidden">${e.title}${e.season ? `, Staffel ${e.season}` : ''}</span>
    ${poster(e, 'w342')}
    <span class="row row--between"><span class="meta-label">${format(e.watched_on, { day: 'numeric', month: 'short', year: 'numeric' })}</span>${starsText(e.rating)}</span>
  </a></li>`;

/** Jeder Filter: Name in der Adresse, Beschriftung, Auswahl und Prüfung eines Eintrags. */
const FILTERS = [
  { key: 'jahr', label: 'Gesehen im Jahr', options: (all) => [...new Set(all.map((e) => e.watched_on.slice(0, 4)))].map((y) => [y, y]), test: (e, v) => e.watched_on.startsWith(v) },
  {
    key: 'sterne', label: 'Sterne',
    options: () => [['10', '5 Sterne'], ...[8, 6, 4, 2].map((n) => [`${n}`, `Ab ${n / 2} ${n === 2 ? 'Stern' : 'Sternen'}`]), ['0', 'Ohne Bewertung']],
    test: (e, v) => (v === '0' ? !e.rating : e.rating >= Number(v)),
  },
  { key: 'art', label: 'Film oder Serie', options: () => [['film', 'Filme'], ['serie', 'Serien']], test: (e, v) => e.kind === v },
];

/** Dialog mit allen Filtern. Ergebnis: die Auswahl oder null beim Schließen. */
async function askFilters(all, active) {
  const modal = openModal({
    title: 'Filter', size: 'small',
    body: html`
      <form class="stack">
        ${FILTERS.map((f) => html`<div class="field"><label for="filter-${f.key}">${f.label}</label><select class="select" id="filter-${f.key}" name="${f.key}">
          <option value="">Alle</option>${f.options(all).map(([value, text]) => html`<option value="${value}" ${active[f.key] === value ? 'selected' : ''}>${text}</option>`)}</select></div>`)}
        <div class="form-actions"><button type="button" class="btn" data-reset>Zurücksetzen</button><button class="btn btn--primary">Anzeigen</button></div>
      </form>`,
  });
  const form = $('form', modal.el);
  form.addEventListener('submit', (e) => { e.preventDefault(); modal.close(Object.fromEntries([...new FormData(form)].filter(([, v]) => v))); });
  $('[data-reset]', form).addEventListener('click', () => modal.close({}));
  return modal.done;
}

export async function diaryView({ root, query, signal }) {
  const all = await api.get('/api/diary', { signal });
  let active = Object.fromEntries(FILTERS.map(({ key }) => [key, query.get(key)]).filter(([, v]) => v));

  let news = null;

  const draw = () => {
    const grid = localStorage.getItem(VIEW_KEY) === 'plakate';
    const count = Object.keys(active).length;
    const entries = all.filter((e) => FILTERS.every((f) => !active[f.key] || f.test(e, active[f.key])));
    const total = all.length === 1 ? '1 Eintrag' : `${all.length} Einträge`;
    render(root, html`
      <div class="page-head"><h1 class="section-title">Tagebuch</h1><span class="meta-label" role="status">${count ? `${entries.length} von ${total}` : total}</span></div>
      <div data-news></div>
      ${all.length ? html`<div class="stack stack--loose">
        <div class="row row--between">
          <div class="seg-group" role="group" aria-label="Ansicht">
            <button type="button" data-view="liste" aria-pressed="${String(!grid)}">Liste</button><button type="button" data-view="plakate" aria-pressed="${String(grid)}">Plakate</button>
          </div>
          <button type="button" class="btn" data-filter>${count ? `Filter (${count})` : 'Filter'}</button>
        </div>
        ${!entries.length ? html`<div class="state-box"><h2 class="panel-title">Kein Eintrag passt</h2><button type="button" class="btn" data-clear>Filter zurücksetzen</button></div>`
          : grid ? html`<ul class="poster-grid">${entries.map(card)}</ul>`
            : byMonth(entries).map((group) => html`<section class="stack stack--tight"><h2 class="shelf-title">${group.name}</h2><ul class="list">${group.entries.map(row)}</ul></section>`)}
      </div>` : html`
        <div class="state-box"><h2 class="panel-title">Noch nichts eingetragen</h2><p class="body-copy">Mit „+ Film“ trägst du ein, was du gesehen hast.</p></div>`}`);

    mountNewsHint($('[data-news]', root), news);
    for (const btn of root.querySelectorAll('[data-view]')) {
      btn.addEventListener('click', () => { localStorage.setItem(VIEW_KEY, btn.dataset.view); draw(); $(`[data-view="${btn.dataset.view}"]`, root).focus(); });
    }
    const apply = (next) => {
      active = next;
      // Steht in der Adresse, damit Zurück von einem Titel die Auswahl behält.
      history.replaceState(null, '', Object.keys(active).length ? `#/?${new URLSearchParams(active)}` : '#/');
      draw();
      $('[data-filter]', root).focus();
    };
    $('[data-filter]', root)?.addEventListener('click', async () => { const next = await askFilters(all, active); if (next && !signal.aborted) apply(next); });
    $('[data-clear]', root)?.addEventListener('click', () => apply({}));
  };
  draw();
  // Kommt nach, damit das Tagebuch nicht auf Jellyfin wartet. Ohne Antwort fehlt nur der Hinweis.
  api.get('/api/news', { signal }).then((found) => { news = found; mountNewsHint($('[data-news]', root), news); }).catch(() => {});
}
