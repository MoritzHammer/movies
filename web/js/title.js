// Seite eines Films oder einer Serie: großes Plakat, Angaben, Watchlist und der eigene Verlauf.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { addToWatchlist, filmInfo, openViewing, poster, setStarted } from './film.js';
import { openPosters } from './posters.js';
import { mountProviders } from './providers.js';

const date = (iso) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', { dateStyle: 'long' });

/** Offline hilft das gespeicherte Tagebuch, wenn der Titel darin steht. */
async function fromDiary({ kind, id }, signal, err) {
  const viewings = (await api.get('/api/diary', { signal })).filter((e) => e.kind === kind && e.tmdb_id === Number(id));
  if (!viewings.length) throw err;
  return { ...viewings[0], id: null, season: null, watchlist_id: null, started: false, viewings };
}

const viewingRow = (v) => html`
  <li><button type="button" class="list-row" data-id="${v.id}" title="Eintrag bearbeiten">
    <span class="grow film-main"><span class="list-row-title">${date(v.watched_on)}</span>
      ${v.season ? html`<span class="meta-label">Staffel ${v.season}</span>` : ''}
      ${v.note ? html`<span class="body-copy">${v.note}</span>` : ''}</span>
    ${starsText(v.rating)}
  </button></li>`;

/** Neuester Eintrag mit Sternen, sonst der neueste überhaupt. season null heißt ganze Serie. */
const latest = (viewings, season) => {
  const own = viewings.filter((v) => v.season === season);
  return own.find((v) => v.rating) ?? own[0];
};

/** Bewertung der ganzen Serie und jeder Staffel. Antippen bewertet oder ändert. */
const ratingRows = ({ viewings, seasons }) => {
  const last = Math.max(seasons ?? 0, ...viewings.map((v) => v.season ?? 0));
  return [null, ...Array.from({ length: last }, (_, i) => i + 1)].map((season) => {
    const entry = latest(viewings, season);
    return html`<li><button type="button" class="list-row" data-rate="${season ?? 0}">
      <span class="grow film-main"><span class="list-row-title">${season ? `Staffel ${season}` : 'Ganze Serie'}</span>${entry ? html`<span class="meta-label">Gesehen am ${date(entry.watched_on)}</span>` : ''}</span>
      ${entry?.rating ? starsText(entry.rating) : html`<span class="meta-label">Bewerten</span>`}
    </button></li>`;
  });
};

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
            ${film.kind === 'serie' ? html`<button type="button" class="btn" data-started aria-pressed="${String(film.started)}">Schaue ich gerade</button>` : ''}
            <button type="button" class="btn" data-posters>Plakat wählen</button>
          </div>
          <section class="stack stack--tight"><h2 class="shelf-title">Wo läuft es?</h2><div class="stack" data-providers></div>
            ${film.jellyseerr ? html`<div><a class="btn" href="${film.jellyseerr}" target="_blank" rel="noopener">In Jellyseerr anfragen</a></div>` : ''}</section>
          ${film.kind === 'serie' ? html`<section class="stack stack--tight"><h2 class="shelf-title">Deine Bewertung</h2><ul class="list">${ratingRows(film)}</ul></section>` : ''}
          <section class="stack stack--tight"><h2 class="shelf-title">Verlauf</h2>
            ${viewings.length ? html`<ul class="list">${viewings.map(viewingRow)}</ul>` : html`<p class="body-copy">Noch nicht gesehen.</p>`}
          </section>
        </div>
      </div>`);

    mountProviders($('[data-providers]', root), film, signal);
    $('[data-seen]', root).addEventListener('click', () => openViewing({ film: { ...film, id: null }, onChanged: load }));
    $('[data-posters]', root).addEventListener('click', () => openPosters({ film, onChanged: load }));
    $('[data-started]', root)?.addEventListener('click', async (e) => {
      e.currentTarget.disabled = true;
      try { await setStarted(film, !film.started); } catch (err) { toast(err.message, { kind: 'error' }); }
      await load();
      $('[data-started]', root)?.focus({ preventScroll: true });
    });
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
    for (const btn of root.querySelectorAll('[data-rate]')) {
      const season = Number(btn.dataset.rate) || null;
      btn.addEventListener('click', () => openViewing({
        film: latest(viewings, season) ?? { ...film, id: null, season },
        onChanged: async () => { await load(); $(`[data-rate="${season ?? 0}"]`, root)?.focus({ preventScroll: true }); },
      }));
    }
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
