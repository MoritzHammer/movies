// Seite eines Films oder einer Serie: Szenenbild als Banner, großes Plakat, Angaben, Sterne, Status und der eigene Verlauf.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { openCorrect, removeTitle } from './correct.js';
import { filmFacts, isOwn, openViewing, poster } from './film.js';
import { openLetterboxd } from './log-letterboxd.js';
import { openOwn } from './own.js';
import { peopleList } from './person.js';
import { openPosters } from './posters.js';
import { mountProviders } from './providers.js';
import { loadRatings, ratingsLine } from './ratings.js';
import { openShare } from './share.js';
import { latest, mountStatus, nextSeason } from './status.js';

const date = (iso) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', { dateStyle: 'long' });

/** Offline hilft das gespeicherte Tagebuch, wenn der Titel darin steht. */
async function fromDiary({ kind, id }, signal, err) {
  const viewings = (await api.get('/api/diary', { signal })).filter((e) => e.kind === kind && e.tmdb_id === Number(id));
  if (!viewings.length) throw err;
  return { ...viewings[0], id: null, season: null, watchlist_id: null, started: false, state: null, viewings };
}

const viewingRow = (v) => html`
  <li><button type="button" class="list-row" data-id="${v.id}" title="Eintrag bearbeiten">
    <span class="grow film-main"><span class="list-row-title">${date(v.watched_on)}</span>
      ${v.season ? html`<span class="meta-label">Staffel ${v.season}</span>` : ''}
      ${v.note ? html`<span class="body-copy">${v.note}</span>` : ''}</span>
    ${starsText(v.rating)}
  </button></li>`;

/** Eine Zeile je Staffel. Antippen bewertet oder ändert. Die Sterne oben gelten der ganzen Serie. */
const seasonRows = (film) => {
  const next = nextSeason(film);
  const count = Math.max(film.seasons ?? 0, ...film.viewings.map((v) => v.season ?? 0));
  return Array.from({ length: count }, (_, i) => i + 1).map((season) => {
    const entry = latest(film.viewings, season);
    return html`<li><button type="button" class="list-row" data-rate="${season}">
      <span class="grow film-main"><span class="list-row-title">Staffel ${season}</span>${entry ? html`<span class="meta-label">Gesehen am ${date(entry.watched_on)}</span>` : ''}</span>
      ${season === next && !film.state ? html`<span class="badge badge--active">Läuft</span>` : entry?.rating ? starsText(entry.rating) : html`<span class="meta-label">Bewerten</span>`}
    </button></li>`;
  });
};

/** Merkt sich, was den Fokus hat, und gibt ihn nach dem Neuzeichnen zurück. */
const FOCUS = ['star', 'status', 'plan', 'priority', 'rate', 'id'];
function keepFocus(root) {
  const { dataset } = root.contains(document.activeElement) ? document.activeElement : {};
  const key = FOCUS.find((k) => dataset?.[k]);
  const selector = key && `[data-${key}="${dataset[key]}"]`;
  return () => { if (selector) $(selector, root)?.focus({ preventScroll: true }); };
}

export async function titleView({ root, params, signal }) {
  let outside;

  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    const film = await api.get(`/api/titles/${params.kind}/${params.id}`, { signal })
      .catch((err) => { if (signal.aborted || ![0, 503].includes(err.status)) throw err; return fromDiary(params, signal, err); });
    const { viewings } = film;
    const entry = viewings.find((v) => v.season === null);
    const shared = latest(viewings) ?? viewings[0];
    const focusAgain = keepFocus(root);
    const planning = $('.plan-fold', root)?.open;
    render(root, html`
      ${film.backdrop ? html`<div class="title-banner"><img src="https://image.tmdb.org/t/p/w1280${film.backdrop}" alt="" decoding="async"></div>` : ''}
      <div class="title-page">
        <div class="title-poster">${poster(film, 'w500')}</div>
        <div class="stack title-main">
          <div class="stack stack--tight">
            <h1 class="serif-heading" tabindex="-1">${film.title}</h1>
            <p class="meta-label">${[isOwn(film) && 'Selbst eingetragen', filmFacts(film), film.genres].filter(Boolean).join(' · ')}</p>
            <div class="meta-label title-ratings" data-ratings>${ratingsLine(film)}</div>
          </div>
          <div class="title-status" data-mine></div>
          ${film.overview ? html`<p class="body-copy">${film.overview}</p>` : ''}
          <div class="row">
            ${film.trailer ? html`<a class="btn" href="https://www.youtube.com/watch?v=${film.trailer}" target="_blank" rel="noopener">Trailer</a>` : ''}
            ${shared ? html`<button type="button" class="btn" data-share>Teilen</button>` : ''}
            ${isOwn(film) ? html`<button type="button" class="btn" data-facts>Angaben ändern</button>` : html`<button type="button" class="btn btn--quiet" data-posters>Plakat wählen</button>`}
            ${film.kind === 'film' && entry && !isOwn(film) ? html`<button type="button" class="btn btn--quiet" data-letterboxd>In Letterboxd eintragen</button>` : ''}
          </div>
        </div>
        ${!isOwn(film) || film.people?.length ? html`<div class="stack title-side">
          ${isOwn(film) ? '' : html`<section class="stack stack--tight"><h2 class="shelf-title">Wo läuft es?</h2>${film.iptv || film.jellyfin ? html`<p class="row">${film.jellyfin ? html`<span class="badge badge--done">Auf Jellyfin vorhanden</span>` : ''}${film.iptv ? html`<span class="badge badge--done">Bei deinem IPTV</span>` : ''}</p>` : ''}<div class="stack" data-providers></div>
            ${film.jellyseerr ? html`<div><a class="btn" href="${film.jellyseerr}" target="_blank" rel="noopener">In Jellyseerr anfragen</a></div>` : ''}</section>`}
          ${film.people?.length ? html`<section class="stack stack--tight" data-people></section>` : ''}
        </div>` : ''}
        <div class="stack title-more">
          ${film.kind === 'serie' ? html`<section class="stack stack--tight"><h2 class="shelf-title">Staffeln</h2><ul class="list">${seasonRows(film)}</ul></section>` : ''}
          <section class="stack stack--tight"><h2 class="shelf-title">Verlauf</h2>
            ${viewings.length ? html`<ul class="list">${viewings.map(viewingRow)}</ul>` : html`<p class="body-copy">Noch nicht gesehen.</p>`}</section>
          ${viewings.length || film.watchlist_id ? html`<div class="row"><button type="button" class="btn btn--quiet" data-correct>Falscher Titel?</button><button type="button" class="btn btn--danger" data-remove>Aus meiner Sammlung entfernen</button></div>` : ''}
        </div>
      </div>`);

    // Lässt sich das Szenenbild nicht laden, sieht die Seite aus wie ohne.
    $('.title-banner img', root)?.addEventListener('error', (e) => e.target.parentElement.remove());
    if (film.people?.length) peopleList($('[data-people]', root), film);
    mountStatus($('[data-mine]', root), { film, refresh: load, rest: planning ? 'offen' : true });
    // Nur einmal je Besuch, auch wenn die Seite nach jeder Änderung neu gezeichnet wird.
    const ratingsEl = $('[data-ratings]', root);
    outside ??= loadRatings(film, signal);
    outside.then((found) => render(ratingsEl, ratingsLine(film, found)));
    if (!isOwn(film)) mountProviders($('[data-providers]', root), film, signal);
    $('[data-facts]', root)?.addEventListener('click', async () => { if (await openOwn({ film })) await load(); });
    $('[data-posters]', root)?.addEventListener('click', () => openPosters({ film, onChanged: load }));
    $('[data-letterboxd]', root)?.addEventListener('click', () => openLetterboxd(film, entry));
    $('[data-share]', root)?.addEventListener('click', () => openShare({ ...film, ...shared }));

    $('[data-correct]', root)?.addEventListener('click', () => openCorrect(film));
    $('[data-remove]', root)?.addEventListener('click', async (e) => {
      e.target.disabled = true;
      try {
        await removeTitle(film, load);
        $('h1', root)?.focus();
      } catch (err) {
        e.target.disabled = false;
        toast(err.message, { kind: 'error' });
      }
    });

    for (const btn of root.querySelectorAll('[data-rate]')) {
      const season = Number(btn.dataset.rate);
      btn.addEventListener('click', () => openViewing({ film: latest(viewings, season) ?? { ...film, id: null, season }, onChanged: load }));
    }
    for (const btn of root.querySelectorAll('[data-id]')) {
      btn.addEventListener('click', () => openViewing({ film: viewings.find((v) => v.id === Number(btn.dataset.id)), onChanged: load }));
    }
    focusAgain();
  };
  await load();
}
