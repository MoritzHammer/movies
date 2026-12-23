// Was Suche und Tagebuch gemeinsam haben: Plakat, Angaben und der Dialog zum Eintragen.
import { api } from '/kit/js/api.js';
import { $, html } from '/kit/js/dom.js';
import { mountStars } from '/kit/js/stars.js';
import { openModal, toast } from '/kit/js/ui.js';

/** size ist eine Breite von TMDB: w154 für Listen, w342 für den Dialog. */
export const poster = (film, size = 'w154') => html`
  <span class="poster" aria-hidden="true"><span class="poster-empty">${[...film.title][0]}</span>${film.poster
    ? html`<img src="https://image.tmdb.org/t/p/${size}${film.poster}" alt="" loading="lazy" decoding="async">` : ''}</span>`;

/** Jahr und, wenn er abweicht, der Originaltitel. */
export const filmInfo = (film) => [film.year, film.original_title !== film.title && film.original_title].filter(Boolean).join(' · ');

const today = () => {
  const now = new Date();
  return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
};

/** Neue Sichtung (film mit tmdb_id) oder vorhandener Eintrag (film mit id). */
export function openViewing({ film, onSaved }) {
  const isNew = !film.id;
  let rating = film.rating ?? null;
  const modal = openModal({
    title: isNew ? 'Film eintragen' : 'Eintrag bearbeiten',
    size: 'small',
    body: html`
      <form class="stack">
        <div class="film-head">${poster(film, 'w342')}<div class="grow"><p class="serif-heading">${film.title}</p><p class="meta-label">${filmInfo(film)}</p></div></div>
        <div class="field"><label for="watched-on">Gesehen am</label><input class="input" type="date" id="watched-on" required min="1900-01-01" max="${today()}" value="${film.watched_on ?? today()}"></div>
        <div class="field"><span class="meta-label">Bewertung, freiwillig</span><div data-stars></div></div>
        <div class="form-actions">
          ${isNew ? '' : html`<button type="button" class="btn btn--danger" data-delete>Löschen</button>`}
          <button class="btn btn--primary">Speichern</button>
        </div>
      </form>`,
  });
  mountStars($('[data-stars]', modal.el), { value: rating, onChange: (v) => { rating = v; } });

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
    await onSaved();
  };
  $('form', modal.el).addEventListener('submit', (e) => {
    e.preventDefault();
    const body = { watched_on: $('#watched-on', modal.el).value, rating };
    run(async () => {
      if (isNew) {
        await api.post('/api/diary', { ...body, tmdb_id: film.tmdb_id });
        toast(`„${film.title}“ steht im Tagebuch.`, { kind: 'ok' });
      } else await api.put(`/api/diary/${film.id}`, body);
    });
  });
  $('[data-delete]', modal.el)?.addEventListener('click', () => run(async () => {
    await api.del(`/api/diary/${film.id}`);
    toast('Eintrag gelöscht.', { actionLabel: 'Rückgängig', onAction: async () => { await api.post(`/api/diary/${film.id}/restore`); await onSaved(); } });
  }));
  return modal;
}
