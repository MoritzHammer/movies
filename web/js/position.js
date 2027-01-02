// Stand bei Angefangenem: „Staffel 2, Folge 5, Minute 23“ oder bei Filmen nur die Minute.
import { api } from '/kit/js/api.js';
import { $, html } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';
import { mountCompanions, offeredTo, withIds } from './together.js';

/** Ausgeschrieben, ohne Stand leer. Eine Minute jenseits der bekannten Laufzeit steht für sich, etwa bei längeren Fassungen. */
export const positionText = (film) => [
  film.at_episode && `Staffel ${film.at_season}, Folge ${film.at_episode}`,
  film.at_minute && `Minute ${film.at_minute}${film.kind === 'film' && film.runtime >= film.at_minute ? ` von ${film.runtime}` : ''}`,
].filter(Boolean).join(', ');

/** Kurz für die Plakate. */
export const positionShort = (film) => (film.at_episode ? `S${film.at_season} F${film.at_episode}` : film.at_minute ? `Min. ${film.at_minute}` : '');

const field = (key, label, max, value, required) => html`<div class="field"><label for="at-${key}">${label}</label>
  <input class="input" type="number" inputmode="numeric" id="at-${key}" min="1" max="${max}" step="1" autocomplete="off" value="${value ?? ''}" ${required ? 'required' : ''}></div>`;

/** Felder für den Stand. season ist der Vorschlag, solange noch nichts gemerkt ist. */
export const positionFields = (film, season) => {
  const isShow = film.kind === 'serie';
  return html`
    <div class="position-fields">
      ${isShow ? [field('season', 'Staffel', 999, film.at_season ?? season ?? 1, true), field('episode', 'Folge', 9999, film.at_episode, true)] : ''}
      ${field('minute', isShow ? 'Minute' : film.runtime ? `Minute, von ${film.runtime}` : 'Minute', 999, film.at_minute, !isShow)}
    </div>`;
};

/** Belebt die Felder in el und gibt zurück, wie man sie ausliest. */
export function mountPosition(el, film) {
  const input = (key) => $(`#at-${key}`, el);
  const number = (key) => Number(input(key)?.value) || null;
  // Bei einer anderen Folge gilt die alte Minute nicht mehr.
  for (const key of film.kind === 'serie' ? ['season', 'episode'] : []) {
    input(key).addEventListener('input', () => { if (number('minute') === film.at_minute) input('minute').value = ''; });
  }
  return () => ({ season: number('season'), episode: number('episode'), minute: number('minute') });
}

export const savePosition = ({ kind, tmdb_id }, at) => api.put('/api/watchlist/position', { kind, tmdb_id, ...at });

/** onChanged() kommt nach jeder Änderung. */
export function openPosition({ film, season, onChanged }) {
  const { kind, tmdb_id } = film;
  const isShow = kind === 'serie';
  const known = !!positionText(film);
  const modal = openModal({
    title: 'Wo bist du gerade?',
    size: 'small',
    body: html`
      <form class="stack">
        <p class="body-copy">${film.title}</p>
        ${positionFields(film, season)}
        ${isShow ? html`<p class="hint">Die Minute ist freiwillig.</p>` : ''}
        <div data-with></div>
        <div class="form-actions">${known ? html`<button type="button" class="btn" data-forget>Stand löschen</button>` : ''}<button class="btn btn--primary">Speichern</button></div>
      </form>`,
  });
  const read = mountPosition(modal.el, film);
  const readPeople = mountCompanions($('[data-with]', modal.el), film);
  const first = $(isShow ? '#at-episode' : '#at-minute', modal.el);
  first.focus();
  first.select();

  const run = async (work) => {
    const buttons = modal.el.querySelectorAll('.form-actions button');
    for (const b of buttons) b.disabled = true;
    try {
      await work();
    } catch (err) {
      for (const b of buttons) b.disabled = false;
      toast(err.message, { kind: 'error' });
      return;
    }
    modal.close(true);
    await onChanged();
  };
  $('form', modal.el).addEventListener('submit', (e) => {
    e.preventDefault();
    const people = readPeople();
    run(async () => {
      await savePosition(film, { ...read(), ...withIds(people) });
      toast(`Stand gemerkt.${offeredTo(people)}`, { kind: 'ok' });
    });
  });
  $('[data-forget]', modal.el)?.addEventListener('click', () => run(async () => {
    await api.del('/api/watchlist/position', { body: { kind, tmdb_id } });
    toast('Stand gelöscht.', { actionLabel: 'Rückgängig', onAction: async () => { await savePosition(film, { season: film.at_season, episode: film.at_episode, minute: film.at_minute }); await onChanged(); } });
  }));
}
