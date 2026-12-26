// Selbst eintragen, was es bei TMDB nicht gibt, und die Angaben dazu ändern.
import { api } from '/kit/js/api.js';
import { $, html } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';

const number = (el) => (el.value ? Number(el.value) : null);

/**
 * Ohne film entsteht ein neuer Titel, name füllt das Feld vor, kind legt die Art fest.
 * Gibt den gespeicherten Titel zurück, nach Abbrechen null.
 */
export async function openOwn({ film = null, name = '', kind = '' }) {
  const fixed = film?.kind ?? kind;
  const modal = openModal({
    title: film ? 'Angaben ändern' : 'Selbst eintragen',
    size: 'small',
    body: html`
      <form class="stack">
        ${film ? '' : html`<p class="body-copy">Für alles, was TMDB nicht kennt. Nur du siehst es.</p>`}
        <div class="field"><label for="own-title">Titel</label><input class="input" id="own-title" required maxlength="200" autocomplete="off" value="${film?.title ?? name}"></div>
        ${fixed ? '' : html`<div class="field"><label for="own-kind">Art</label><select class="select" id="own-kind"><option value="film">Film</option><option value="serie">Serie</option></select></div>`}
        <div class="field"><label for="own-year">Jahr, freiwillig</label><input class="input" id="own-year" type="number" inputmode="numeric" min="1870" max="2099" value="${film?.year ?? ''}"></div>
        <div class="field"><label for="own-runtime">Laufzeit in Minuten, freiwillig</label><input class="input" id="own-runtime" type="number" inputmode="numeric" min="1" max="2000" value="${film?.runtime ?? ''}"></div>
        <div class="field" data-seasons ${fixed === 'serie' ? '' : 'hidden'}><label for="own-seasons">Staffeln, freiwillig</label><input class="input" id="own-seasons" type="number" inputmode="numeric" min="1" max="100" value="${film?.seasons ?? ''}"></div>
        <div class="form-actions"><button class="btn btn--primary">${film ? 'Speichern' : 'Weiter'}</button></div>
      </form>`,
  });
  const field = (id) => $(`#own-${id}`, modal.el);
  const chosen = () => fixed || field('kind').value;
  field('kind')?.addEventListener('change', () => { $('[data-seasons]', modal.el).hidden = chosen() !== 'serie'; });
  $('form', modal.el).addEventListener('submit', async (e) => {
    e.preventDefault();
    const button = $('.btn--primary', modal.el);
    const body = { title: field('title').value, year: number(field('year')), runtime: number(field('runtime')), seasons: chosen() === 'serie' ? number(field('seasons')) : null };
    button.disabled = true;
    try {
      if (film) await api.put(`/api/titles/${film.kind}/${film.tmdb_id}`, body);
      modal.close(film ?? await api.post(`/api/titles/${chosen()}`, body));
    } catch (err) {
      button.disabled = false;
      toast(err.message, { kind: 'error' });
    }
  });
  field('title').focus();
  return (await modal.done) || null;
}
