// „Wo läuft es?“: Anbieter in Deutschland. Die Daten stammen von JustWatch, das muss dabeistehen.
import { api } from '/kit/js/api.js';
import { html, render } from '/kit/js/dom.js';

const GROUPS = [['free', 'Gratis'], ['subscription', 'Im Abo'], ['buy', 'Kostet extra']];
// Was es kostet, steht bei jedem Anbieter. Preise in Euro liefert TMDB nicht.
const COSTS = { free: 'Gratis', ads: 'Gratis mit Werbung', subscription: 'Abo nötig', rent: 'Leihen', buy: 'Kaufen', rent_or_buy: 'Leihen oder kaufen' };
/** link führt zur Seite des Titels bei TMDB mit den Angeboten selbst. */
const source = (link) => html`<p class="hint">Angaben für Deutschland von <a class="text-link" href="https://www.justwatch.com/de" target="_blank" rel="noopener">JustWatch</a>, über ${link ? html`<a class="text-link" href="${link}" target="_blank" rel="noopener">TMDB</a>` : 'TMDB'}.</p>`;

const provider = (p) => html`<li class="provider">${p.logo ? html`<img src="https://image.tmdb.org/t/p/w92${p.logo}" alt="" loading="lazy" decoding="async">` : ''}<span>${p.name}<small class="provider-cost">${p.mine ? html`<span class="badge badge--done">In deinem Abo</span>` : COSTS[p.cost]}</small></span></li>`;

/** Lädt nach, damit die Seite nicht auf TMDB wartet. Ohne Antwort bleibt der Rest nutzbar. */
export async function mountProviders(el, film, signal) {
  render(el, html`<p class="meta-label">Anbieter laden …</p>`);
  let found;
  try {
    found = await api.get(`/api/titles/${film.kind}/${film.tmdb_id}/providers`, { signal });
  } catch {
    if (!signal.aborted) render(el, html`<p class="body-copy">Die Anbieter lassen sich gerade nicht laden.</p>`);
    return;
  }
  // „Gratis“ steht auch da, wenn es nichts gibt, sonst bleibt offen, ob nachgesehen wurde.
  const groups = GROUPS.some(([key]) => found[key].length) ? GROUPS.filter(([key]) => key === 'free' || found[key].length) : [];
  render(el, html`
    ${groups.length ? groups.map(([key, label]) => html`<div class="stack stack--tight"><h3 class="meta-label">${label}</h3>${found[key].length ? html`<ul class="row providers">${found[key].map(provider)}</ul>` : html`<p class="body-copy">Zurzeit nirgends gratis.</p>`}</div>`)
      : html`<p class="body-copy">Zurzeit bei keinem Anbieter in Deutschland.</p>`}
    ${source(found.link)}`);
}
