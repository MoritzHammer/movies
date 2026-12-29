// Jahres-Watchlist: einen Titel für dieses oder das nächste Jahr vormerken. Die Liste selbst zeigt year-list.js.
import { api } from '/kit/js/api.js';
import { html } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';

/** Dieses und das nächste Jahr, wie in der Bibliothek. */
export const planYears = () => { const now = new Date().getFullYear(); return [now, now + 1]; };

export const planPath = (year, { kind, tmdb_id }) => `/api/year-list/${year}/${kind}/${tmdb_id}`;

export const planField = ({ list_years = [] }) => html`<div class="field" role="group" aria-label="Watchlist für ein Jahr"><span class="meta-label">In welchem Jahr sehen?</span>
  <div class="row">${planYears().map((year) => html`<button type="button" class="btn" data-plan="${year}" aria-pressed="${list_years.includes(year)}">${year}</button>`)}</div></div>`;

/** Schaltet um: vorgemerkt oder nicht. */
export async function savePlan(film, year) {
  if (film.list_years?.includes(year)) {
    await api.del(planPath(year, film));
    toast(`„${film.title}“ ist von der Watchlist ${year} genommen.`);
  } else {
    await api.put(planPath(year, film));
    toast(`„${film.title}“ steht auf der Watchlist ${year}.`, { kind: 'ok' });
  }
}
