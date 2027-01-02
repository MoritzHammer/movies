import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';
import { poster } from './film.js';

/** Zeigt alle Plakate von TMDB groß zur Auswahl. onChanged kommt nach dem Wechsel und nach „Rückgängig“. */
export async function openPosters({ film, onChanged }) {
  const url = `/api/titles/${film.kind}/${film.tmdb_id}/poster`;
  const modal = openModal({ title: 'Plakat wählen', body: html`<p class="meta-label" role="status">Plakate laden …</p>` });
  const body = $('.modal-body', modal.el);
  let paths;
  try {
    paths = await api.get(`${url}s`);
  } catch (err) {
    render(body, html`<div class="alert-box" role="alert"><span>${err.message}</span></div>`);
    return;
  }
  if (!paths.length) { render(body, html`<p class="body-copy">TMDB hat keine Plakate zu diesem Titel.</p>`); return; }
  render(body, html`<ul class="poster-grid">${paths.map((path, i) => html`
    <li><button type="button" class="poster-choice" data-path="${path}" aria-pressed="${path === film.poster}" aria-label="Plakat ${i + 1}">${poster({ ...film, poster: path }, 'w342', { quick: false })}</button></li>`)}</ul>`);
  body.addEventListener('click', async (e) => {
    const path = e.target.closest('[data-path]')?.dataset.path;
    if (!path) return;
    try {
      await api.put(url, { path });
    } catch (err) {
      toast(err.message, { kind: 'error' });
      return;
    }
    modal.close(true);
    toast('Plakat geändert.', { kind: 'ok', actionLabel: 'Rückgängig', onAction: async () => { await api.put(url, { path: film.poster }); await onChanged(); } });
    await onChanged();
  });
}
