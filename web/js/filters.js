// Dialog mit Auswahlfeldern für Sammlung und Tagebuch.
import { $, html } from '/kit/js/dom.js';
import { openModal } from '/kit/js/ui.js';

/** Jeder Filter: Name in der Adresse, Beschriftung, Auswahl und Prüfung eines Eintrags. */
export const STARS = {
  key: 'sterne', label: 'Sterne',
  options: () => [['10', '5 Sterne'], ...[8, 6, 4, 2].map((n) => [`${n}`, `Ab ${n / 2} ${n === 2 ? 'Stern' : 'Sternen'}`]), ['0', 'Ohne Bewertung']],
  test: (e, v) => (v === '0' ? !e.rating : e.rating >= Number(v)),
};
export const KIND = { key: 'art', label: 'Film oder Serie', options: () => [['film', 'Filme'], ['serie', 'Serien']], test: (e, v) => e.kind === v };

export const readFilters = (filters, query) => Object.fromEntries(filters.map(({ key }) => [key, query.get(key)]).filter(([, v]) => v));
export const applyFilters = (filters, active, list) => list.filter((e) => filters.every((f) => !active[f.key] || f.test(e, active[f.key])));

/** Ergebnis: die Auswahl oder null beim Schließen. sorts ist eine Liste aus Wert und Beschriftung. */
export async function askFilters({ filters, all, active, sorts, sort }) {
  const field = (key, label, options, selected) => html`<div class="field"><label for="filter-${key}">${label}</label><select class="select" id="filter-${key}" name="${key}">
    ${options.map(([value, text]) => html`<option value="${value}" ${selected === value ? 'selected' : ''}>${text}</option>`)}</select></div>`;
  const modal = openModal({
    title: sorts ? 'Sortieren und filtern' : 'Filter', size: 'small',
    body: html`
      <form class="stack">
        ${sorts ? field('sort', 'Sortieren', sorts, sort) : ''}
        ${filters.map((f) => field(f.key, f.label, [['', 'Alle'], ...f.options(all)], active[f.key]))}
        <div class="form-actions"><button type="button" class="btn" data-reset>Zurücksetzen</button><button class="btn btn--primary">Anzeigen</button></div>
      </form>`,
  });
  const form = $('form', modal.el);
  form.addEventListener('submit', (e) => { e.preventDefault(); modal.close(Object.fromEntries([...new FormData(form)].filter(([, v]) => v))); });
  $('[data-reset]', form).addEventListener('click', () => modal.close({}));
  return modal.done;
}
