// Seite eines Films oder einer Serie: großes Plakat, Angaben, Watchlist und der eigene Verlauf.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { addToWatchlist, filmInfo, openViewing, poster } from './film.js';
import { openPosters } from './posters.js';

const date = (iso) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', { dateStyle: 'long' });

/** Offline hilft das gespeicherte Tagebuch, wenn der Titel darin steht. */
async function fromDiary({ kind, id }, signal, err) {
  const viewings = (await api.get('/api/diary', { signal })).filter((e) => e.kind === kind && e.tmdb_id === Number(id));
  if (!viewings.length) throw err;
  return { ...viewings[0], id: null, season: null, watchlist_id: null, viewings };
}

const viewingRow = (v) => html`
  <li><button type="button" class="list-row" data-id="${v.id}" title="Eintrag bearbeiten">
    <span class="grow film-main"><span class="list-row-title">${date(v.watched_on)}</span>
      ${v.season ? html`<span class="meta-label">Staffel ${v.season}</span>` : ''}
      ${v.note ? html`<span class="body-copy">${v.note}</span>` : ''}</span>
    ${starsText(v.rating)}
  </button></li>`;

export async function titleView({ root, params, signal }) {
  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    const film = await api.get(`/api/titles/${params.kind}/${params.id}`, { signal })
      .catch((err) => { if (signal.aborted || ![0, 503].includes(err.status)) throw err; return fromDiary(params, signal, err); });
    document.title = `${film.title} · Movies`;
    const { viewings, watchlist_id: listed } = film;
    render(root, html`
      <div class="title-page">
        <div class="title-poster">${poster(film, 'w500')}</div>
        <div class="stack">
          <div class="stack stack--tight"><h1 class="serif-heading">${film.title}</h1><p class="meta-label">${filmInfo(film)}</p></div>
          <div class="row">
            <button type="button" class="btn btn--primary" data-seen>Gesehen</button>
            <button type="button" class="btn" data-watchlist>${listed ? 'Von der Watchlist nehmen' : 'Auf die Watchlist'}</button>
            <button type="button" class="btn" data-posters>Plakat wählen</button>
          </div>
          <section class="stack stack--tight"><h2 class="shelf-title">Verlauf</h2>
            ${viewings.length ? html`<ul class="list">${viewings.map(viewingRow)}</ul>` : html`<p class="body-copy">Noch nicht gesehen.</p>`}
          </section>
        </div>
      </div>`);

    $('[data-seen]', root).addEventListener('click', () => openViewing({ film: { ...film, id: null }, onChanged: load }));
    $('[data-posters]', root).addEventListener('click', () => openPosters({ film, onChanged: load }));
    $('[data-watchlist]', root).addEventListener('click', async (e) => {
      e.currentTarget.disabled = true;
      try {
        if (listed) {
          await api.del(`/api/watchlist/${listed}`);
          toast('Von der Watchlist genommen.', { actionLabel: 'Rückgängig', onAction: async () => { await api.post(`/api/watchlist/${listed}/restore`); await load(); } });
        } else await addToWatchlist(film);
      } catch (err) {
        toast(err.message, { kind: 'error' });
      }
      await load();
      $('[data-watchlist]', root)?.focus({ preventScroll: true });
    });
    for (const btn of root.querySelectorAll('[data-id]')) {
      const entry = viewings.find((v) => v.id === Number(btn.dataset.id));
      btn.addEventListener('click', () => openViewing({
        film: entry,
        onChanged: async () => { await load(); $(`[data-id="${entry.id}"]`, root)?.focus({ preventScroll: true }); },
      }));
    }
  };
  await load();
}
