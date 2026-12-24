// Seite eines Films oder einer Serie: Szenenbild, Angaben, Sterne, Status, Notiz und der eigene Verlauf.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { filmFacts, openViewing, poster } from './film.js';
import { openLetterboxd } from './log-letterboxd.js';
import { openPosters } from './posters.js';
import { mountProviders } from './providers.js';
import { loadRatings, ratingsLine } from './ratings.js';
import { openShare } from './share.js';
import { latest, mountStatus, nextSeason, saveEntry } from './status.js';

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

/** Eine Zeile je Staffel. Antippen bewertet oder ändert. Die Sterne oben gelten der ganzen Serie. */
const seasonRows = (film) => {
  const next = nextSeason(film);
  const count = Math.max(film.seasons ?? 0, ...film.viewings.map((v) => v.season ?? 0));
  return Array.from({ length: count }, (_, i) => i + 1).map((season) => {
    const entry = latest(film.viewings, season);
    return html`<li><button type="button" class="list-row" data-rate="${season}">
      <span class="grow film-main"><span class="list-row-title">Staffel ${season}</span>${entry ? html`<span class="meta-label">Gesehen am ${date(entry.watched_on)}</span>` : ''}</span>
      ${season === next ? html`<span class="badge badge--active">Läuft</span>` : entry?.rating ? starsText(entry.rating) : html`<span class="meta-label">Bewerten</span>`}
    </button></li>`;
  });
};

/** Merkt sich, was den Fokus hat, und gibt ihn nach dem Neuzeichnen zurück. */
const FOCUS = ['star', 'status', 'rate', 'id'];
function keepFocus(root) {
  const { dataset } = root.contains(document.activeElement) ? document.activeElement : {};
  const key = FOCUS.find((k) => dataset?.[k]);
  const selector = key && `[data-${key}="${dataset[key]}"]`;
  return () => { if (selector) $(selector, root)?.focus({ preventScroll: true }); };
}

export async function titleView({ root, params, signal, onLeave }) {
  let saveNote = async () => {};
  let outside;

  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    const film = await api.get(`/api/titles/${params.kind}/${params.id}`, { signal })
      .catch((err) => { if (signal.aborted || ![0, 503].includes(err.status)) throw err; return fromDiary(params, signal, err); });
    const { viewings } = film;
    const entry = viewings.find((v) => v.season === null);
    const shared = latest(viewings) ?? viewings[0];
    const focusAgain = keepFocus(root);
    render(root, html`
      <section class="hero">
        ${film.backdrop ? html`<img class="hero-image" src="https://image.tmdb.org/t/p/w1280${film.backdrop}" alt="" decoding="async">` : ''}
        <div class="wrap hero-inner">
          <div class="title-poster">${poster(film, 'w500')}</div>
          <div class="hero-info">
            <h1 class="serif-heading">${film.title}</h1>
            <p class="hero-meta">${filmFacts(film)}</p>
            <div class="hero-meta hero-ratings" data-ratings>${ratingsLine(film)}</div>
            ${film.genres ? html`<p class="hero-meta">${film.genres}</p>` : ''}
            ${film.overview ? html`<p class="hero-text only-desktop">${film.overview}</p>` : ''}
          </div>
        </div>
      </section>
      <div class="title-mine">
        <div class="title-status" data-mine></div>
        ${entry ? html`<div class="field title-note"><label for="title-note">Notiz</label><input class="input" id="title-note" maxlength="1000" autocomplete="off" enterkeyhint="done" value="${entry.note ?? ''}"></div>` : ''}
        <div class="row title-actions">
          ${film.trailer ? html`<a class="btn" href="https://www.youtube.com/watch?v=${film.trailer}" target="_blank" rel="noopener">Trailer</a>` : ''}
          ${shared ? html`<button type="button" class="btn" data-share>Teilen</button>` : ''}
          <button type="button" class="btn" data-posters>Plakat wählen</button>
          ${film.kind === 'film' && entry ? html`<button type="button" class="btn" data-letterboxd>In Letterboxd eintragen</button>` : ''}
        </div>
      </div>
      <div class="title-more">
        ${film.overview ? html`<p class="body-copy only-mobile">${film.overview}</p>` : ''}
        ${film.kind === 'serie' ? html`<section class="stack stack--tight"><h2 class="shelf-title">Staffeln</h2><ul class="list">${seasonRows(film)}</ul></section>` : ''}
        <section class="stack stack--tight"><h2 class="shelf-title">Verlauf</h2>
          ${viewings.length ? html`<ul class="list">${viewings.map(viewingRow)}</ul>` : html`<p class="body-copy">Noch nicht gesehen.</p>`}</section>
        <section class="stack stack--tight"><h2 class="shelf-title">Wo läuft es?</h2><div class="stack" data-providers></div>
          ${film.jellyseerr ? html`<div><a class="btn" href="${film.jellyseerr}" target="_blank" rel="noopener">In Jellyseerr anfragen</a></div>` : ''}</section>
      </div>`);

    // Ohne Szenenbild bleibt der dunkle Grund stehen.
    $('.hero-image', root)?.addEventListener('error', (e) => e.target.remove());
    mountStatus($('[data-mine]', root), { film, refresh: load });
    // Nur einmal je Besuch, auch wenn die Seite nach jeder Änderung neu gezeichnet wird.
    const ratingsEl = $('[data-ratings]', root);
    outside ??= loadRatings(film, signal);
    outside.then((found) => render(ratingsEl, ratingsLine(film, found)));
    mountProviders($('[data-providers]', root), film, signal);
    $('[data-posters]', root).addEventListener('click', () => openPosters({ film, onChanged: load }));
    $('[data-letterboxd]', root)?.addEventListener('click', () => openLetterboxd(film, entry));
    $('[data-share]', root)?.addEventListener('click', () => openShare({ ...film, ...shared }));

    const note = $('#title-note', root);
    saveNote = async () => {
      const value = note?.value.trim() ?? '';
      if (!note || value === (entry.note ?? '')) return;
      const before = entry.note;
      entry.note = value;
      try {
        await saveEntry(entry, { note: value });
        toast('Notiz gespeichert.', { kind: 'ok' });
        await load();
      } catch (err) {
        entry.note = before;
        toast(err.message, { kind: 'error' });
      }
    };
    note?.addEventListener('change', () => saveNote());
    note?.addEventListener('keydown', (e) => { if (e.key === 'Enter') note.blur(); });

    for (const btn of root.querySelectorAll('[data-rate]')) {
      const season = Number(btn.dataset.rate);
      btn.addEventListener('click', () => openViewing({ film: latest(viewings, season) ?? { ...film, id: null, season }, onChanged: load }));
    }
    for (const btn of root.querySelectorAll('[data-id]')) {
      btn.addEventListener('click', () => openViewing({ film: viewings.find((v) => v.id === Number(btn.dataset.id)), onChanged: load }));
    }
    focusAgain();
  };
  // Wer mitten im Tippen zurückgeht, behält seine Notiz.
  onLeave(() => saveNote());
  await load();
}
