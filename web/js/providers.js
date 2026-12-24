// „Wo läuft es?“: Anbieter in Deutschland. Die Daten stammen von JustWatch, das muss dabeistehen.
import { api } from '/kit/js/api.js';
import { html, render } from '/kit/js/dom.js';

const GROUPS = [['subscription', 'Im Abo'], ['free', 'Kostenlos'], ['buy', 'Leihen oder kaufen']];
/** link führt zur Seite des Titels bei TMDB mit den Angeboten selbst. */
const source = (link) => html`<p class="hint">Angaben für Deutschland von <a class="text-link" href="https://www.justwatch.com/de" target="_blank" rel="noopener">JustWatch</a>, über ${link ? html`<a class="text-link" href="${link}" target="_blank" rel="noopener">TMDB</a>` : 'TMDB'}.</p>`;

const provider = (p) => html`<li class="provider">${p.logo ? html`<img src="https://image.tmdb.org/t/p/w92${p.logo}" alt="" loading="lazy" decoding="async">` : ''}<span>${p.name}</span></li>`;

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
  const groups = GROUPS.filter(([key]) => found[key].length);
  render(el, html`
    ${groups.length ? groups.map(([key, label]) => html`<div class="stack stack--tight"><h3 class="meta-label">${label}</h3><ul class="row">${found[key].map(provider)}</ul></div>`)
      : html`<p class="body-copy">Zurzeit bei keinem Anbieter in Deutschland.</p>`}
    ${source(found.link)}`);
}
