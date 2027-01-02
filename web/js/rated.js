// Eigene Bewertungen: Verteilung für die Statistik und die Seite mit den Plakaten je Sternzahl.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { filmLink, poster } from './film.js';

const KINDS = [['', 'Alles'], ['film', 'Filme'], ['serie', 'Serien']];

/** 9 wird zu „4,5“. */
export const stars = (rating) => (rating / 2).toLocaleString('de-DE');
export const count = (n, one, many) => `${n.toLocaleString('de-DE')} ${n === 1 ? one : many}`;

/** Jeder Film, jede Serie und jede Staffel einmal, mit den neuesten Sternen. entries kommt mit dem Neuesten zuerst. */
export function ratedTitles(entries) {
  const titles = new Map();
  for (const e of entries) {
    const key = [e.kind, e.tmdb_id, e.season].join();
    if (e.rating && !titles.has(key)) titles.set(key, e);
  }
  return [...titles.values()];
}

/** Auswahl aus der Adresse. Ein Jahr ohne Einträge gilt nicht. */
export const readPeriod = (query, years) => ({
  jahr: years.includes(query.get('jahr')) ? query.get('jahr') : '',
  art: KINDS.some(([key]) => key === query.get('art')) ? query.get('art') : '',
});
/** Nachgetragenes ohne Jahr zählt nur über alle Jahre. */
export const yearsOf = (entries) => [...new Set(entries.filter((e) => /^\d/.test(e.watched_on)).map((e) => e.watched_on.slice(0, 4)))];
export const inPeriod = (entries, { jahr, art }) => entries.filter((e) => (!art || e.kind === art) && e.watched_on.startsWith(jahr));
export const periodLink = (path, period) => {
  const active = Object.entries(period).filter(([, v]) => v);
  return active.length ? `${path}?${new URLSearchParams(active)}` : path;
};

/** Filme oder Serien und das Jahr. */
export const periodBar = ({ jahr, art }, years) => html`
  <div class="row row--between">
    <div class="seg-group" role="group" aria-label="Filme oder Serien">${KINDS.map(([key, label]) => html`<button type="button" data-kind="${key}" aria-pressed="${key === art}">${label}</button>`)}</div>
    <select class="select sort-select" data-year aria-label="Jahr"><option value="">Alle Jahre</option>${years.map((y) => html`<option value="${y}" ${y === jahr ? 'selected' : ''}>${y}</option>`)}</select>
  </div>`;

/** Die Auswahl steht in der Adresse, damit Zurück und Neuladen sie behalten. */
export function bindPeriod(root, path, period, draw) {
  const apply = (focus) => {
    history.replaceState(null, '', periodLink(path, period));
    draw();
    $(focus, root).focus({ preventScroll: true });
  };
  for (const btn of root.querySelectorAll('[data-kind]')) btn.addEventListener('click', () => { period.art = btn.dataset.kind; apply(`[data-kind="${period.art}"]`); });
  $('[data-year]', root).addEventListener('change', (e) => { period.jahr = e.target.value; apply('[data-year]'); });
}

const card = (e) => html`
  <li><a href="${filmLink(e)}"><span class="visually-hidden">${e.title}</span>${poster(e, 'w342')}${e.season ? html`<span class="badge badge--season">Staffel ${e.season}</span>` : ''}</a></li>`;

const group = (rating, titles) => html`
  <section class="stack" data-rating="${rating}" aria-labelledby="rated-${rating}">
    <div class="rated-head"><h2 class="big-number" id="rated-${rating}">${stars(rating)}<svg class="rated-star" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2.4l2.9 6 6.6.9-4.8 4.6 1.2 6.6L12 17.3 6.1 20.5l1.2-6.6-4.8-4.6 6.6-.9z"/></svg><span class="visually-hidden"> Sterne</span></h2><p class="meta-label">${count(titles.length, 'Titel', 'Titel')}</p></div>
    <ul class="wall">${titles.map(card)}</ul>
  </section>`;

export async function ratedView({ root, query, signal }) {
  const all = await api.get('/api/diary', { signal });
  const years = yearsOf(all);
  const period = readPeriod(query, years);

  const draw = () => {
    const titles = ratedTitles(inPeriod(all, period));
    const groups = Array.from({ length: 10 }, (_, i) => 10 - i).map((r) => [r, titles.filter((e) => e.rating === r)]).filter(([, list]) => list.length);
    render(root, html`
      <div class="page-head"><h1 class="section-title">Deine Bewertungen</h1></div>
      <div class="stack stack--loose">
        ${periodBar(period, years)}
        ${groups.length ? groups.map(([rating, list]) => group(rating, list))
          : emptyState({ title: 'Noch keine Bewertung', text: 'Sobald du Sterne vergibst, stehen die Titel hier.' })}
      </div>`);
    bindPeriod(root, '#/bewertungen', period, draw);
  };
  draw();
  // Kommt man von einer Säule der Verteilung, geht es gleich zu diesen Sternen.
  if (/^\d+$/.test(query.get('sterne') ?? '')) $(`[data-rating="${query.get('sterne')}"]`, root)?.scrollIntoView();
}
