// Statistik zu Schauspielern, Regie, Genres und Ländern. Das rechnet der Server, weil im Tagebuch keine Namen stehen.
import { api } from '/kit/js/api.js';
import { html, render } from '/kit/js/dom.js';
import { count, periodLink } from './rated.js';
import { personLink } from './person.js';

const regions = new Intl.DisplayNames('de', { type: 'region' });

/** Zeilen mit Balken. Mit href führt der Name zu einer Seite. */
export const barList = (bars) => {
  const max = Math.max(1, ...bars.map((b) => b.n));
  return html`<ul class="stack">${bars.map((b) => html`<li class="bar-row">${b.href ? html`<a class="bar-link" href="${b.href}">${b.label}</a>` : html`<span>${b.label}</span>`}<strong>${b.n.toLocaleString('de-DE')}</strong><span class="bar-track"><span data-value="${(100 * b.n) / max}"></span></span></li>`)}</ul>`;
};

/** Die Länge setzt erst das Skript, weil die CSP style-Attribute verbietet. */
export const showBars = (el) => { for (const bar of el.querySelectorAll('[data-value]')) bar.style.setProperty('--value', `${bar.dataset.value}%`); };

/** Lädt nach. Ohne Antwort fehlt nur dieser Teil. */
export async function mountTaste(el, period, signal) {
  let top;
  try {
    top = await api.get(periodLink('/api/stats/top', period), { signal });
  } catch {
    return;
  }
  if (!el.isConnected) return; // Inzwischen gilt eine andere Auswahl.
  const people = (list) => list.map((p) => ({ label: p.name, n: p.n, href: personLink(p) }));
  const none = html`<p class="body-copy">Noch niemand in mehr als einem Titel.</p>`;
  const panel = (title, bars, empty) => (bars.length || empty ? html`<section class="panel stack"><h2 class="panel-title">${title}</h2>${bars.length ? barList(bars) : empty}</section>` : '');
  if (!top.genres.length && !top.cast.length && !top.missing) return;
  render(el, html`<div class="stack"><h2 class="shelf-title">Was dir oft begegnet</h2>
    <p class="hint">Jeder Titel zählt einmal.${top.missing ? ` Bei ${count(top.missing, 'Titel', 'Titeln')} fehlen noch Angaben, sie kommen nach und nach dazu.` : ''}</p>
    <div class="stats-grid stats-grid--taste">
      ${panel('Schauspieler', people(top.cast), none)}
      ${period.art === 'serie' ? '' : panel('Regie', people(top.directors), none)}
      ${panel('Genres', top.genres.map((g) => ({ label: g.name, n: g.n })))}
      ${panel('Länder', top.countries.map((c) => ({ label: regions.of(c.name), n: c.n })))}
    </div></div>`);
  showBars(el);
}
