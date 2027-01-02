// Was alle Ansichten gemeinsam haben: Plakat, Angaben und der Dialog zum Eintragen.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { posterShapes } from '/kit/js/shapes.js';
import { mountStars } from '/kit/js/stars.js';
import { openModal, toast } from '/kit/js/ui.js';
import { openLetterboxd } from './log-letterboxd.js';
import { mountPosition, positionFields, positionText, savePosition } from './position.js';
import { openShare } from './share.js';
import { mountCompanions, offeredTo, withIds } from './together.js';

const image = (path, size) => html`<img src="https://image.tmdb.org/t/p/${size}${path}" alt="" loading="lazy" decoding="async">`;

/**
 * size ist eine Breite von TMDB: w154 für Listen, w342 für Wand und Dialog, w500 für die Seite. Fehlt das Bild, stehen Formen da.
 * An data-quick erkennt quick.js, welcher Titel sich beim langen Drücken öffnet. quick: false nur dort, wo der Dialog schon diesem Titel gilt.
 */
export const poster = (film, size = 'w154', { quick = true } = {}) => html`
  <span class="poster" aria-hidden="true" data-title="${film.title}" ${quick ? html`data-quick="${film.kind}/${film.tmdb_id}"` : ''}>${film.poster ? image(film.poster, size) : posterShapes(film.title)}</span>`;

/** Foto einer Person. Der Anfangsbuchstabe liegt darunter und bleibt stehen, wenn das Bild fehlt. */
export const portrait = (person, size) => html`
  <span class="poster" aria-hidden="true"><span class="poster-empty">${[...person.name][0]}</span>${person.photo ? image(person.photo, size) : ''}</span>`;

/** Für Bilder, die sich nicht laden lassen: beim Plakat Formen, beim Foto der Buchstabe darunter. */
export function replaceBroken(img) {
  const { title } = img.parentElement.dataset;
  if (title) render(img.parentElement, posterShapes(title));
  else img.remove();
}

export const decimal = (n) => n.toLocaleString('de-DE', { minimumFractionDigits: 1, maximumFractionDigits: 1 });

/** Durchschnitt bei TMDB, von 0 bis 10. Ohne Stimmen gibt es keinen. */
export const tmdbRating = (film) => (film.tmdb_votes > 0 ? `TMDB ${decimal(film.tmdb_rating)}` : '');

/** Staffel oder „Serie“, Jahr, abweichender Originaltitel und Laufzeit. */
export const filmFacts = (film) => [
  film.season ? `Staffel ${film.season}` : film.kind === 'serie' && 'Serie',
  film.year,
  film.original_title !== film.title && film.original_title,
  film.runtime && `${film.runtime} Min.${film.kind === 'serie' ? ' je Folge' : ''}`,
].filter(Boolean).join(' · ');

/** Dasselbe mit der Bewertung bei TMDB. */
export const filmInfo = (film) => [filmFacts(film), tmdbRating(film)].filter(Boolean).join(' · ');

/** Selbst eingetragen: Dazu gibt es bei TMDB und Letterboxd nichts. */
export const isOwn = (film) => film.tmdb_id < 0;

export const filmLink = (film) => `#/titel/${film.kind}/${film.tmdb_id}`;

export const today = () => {
  const now = new Date();
  return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
};

/** Der Tag einer Sichtung. Nachgetragenes hat nur ein Jahr („2024“), eine Grenze („-2024“ heißt vor 2024) oder nichts davon (leer). */
export const isDay = (on) => on.length === 10;
export const isBefore = (on) => on.startsWith('-');
const rough = (on) => (isBefore(on) ? `vor ${on.slice(1)}` : on);
export const dayText = (on, options = { dateStyle: 'long' }) => (isDay(on) ? new Date(`${on}T12:00`).toLocaleDateString('de-DE', options) : isBefore(on) ? `Vor ${on.slice(1)}` : on || 'Ohne Datum');
export const seenText = (on) => (isDay(on) ? `Gesehen am ${dayText(on)}` : on ? `Gesehen ${rough(on)}` : 'Gesehen, ohne Datum');

const FIRST_YEAR = 1950;
/** Vom laufenden Jahr rückwärts, erst „2024“, dann „Vor 2024“. */
export const yearOptions = (selected) => {
  const now = new Date().getFullYear();
  const first = Math.min(FIRST_YEAR, Math.abs(Number(selected)) || now);
  const years = Array.from({ length: now - first + 1 }, (_, i) => `${now - i}`);
  const group = (label, values) => html`<optgroup label="${label}">${values.map((on) => html`<option value="${on}" ${on === selected ? 'selected' : ''}>${dayText(on)}</option>`)}</optgroup>`;
  return [group('In diesem Jahr', years), group('Irgendwann davor', years.map((y) => `-${y}`))];
};

const WHEN = [['tag', 'Tag'], ['jahr', 'Ungefähr'], ['offen', 'Weiß nicht']];

export async function addToWatchlist(film) {
  await api.post('/api/watchlist', { kind: film.kind, tmdb_id: film.tmdb_id });
  toast(`„${film.title}“ steht auf der Watchlist.`, { kind: 'ok' });
}

/** „Schaue ich gerade“ ein- oder ausschalten. Aus heißt: wieder nur vorgemerkt. */
export async function setStarted(film, started) {
  await api.post('/api/watchlist', { kind: film.kind, tmdb_id: film.tmdb_id, started });
  toast(started ? `„${film.title}“ steht unter „Schaue ich gerade“.` : `„${film.title}“ ist wieder nur vorgemerkt.`, { kind: 'ok' });
}

/** Eine Serie ruht („pausiert“) oder geht nicht weiter („abgebrochen“). null heißt: weiterschauen. */
export async function setState(film, state) {
  if (!state) { await setStarted(film, true); return; }
  await api.post('/api/watchlist', { kind: film.kind, tmdb_id: film.tmdb_id, state });
  toast(`„${film.title}“ ist ${state}.`, { kind: 'ok' });
}

const PARTLY = 'folge';

/** partly bietet auch „Nur bis zu einer Folge“ an. selected ist eine Staffel oder PARTLY. */
const seasonOptions = (count, selected, partly) => html`<option value="">Ganze Serie</option>
  ${partly ? html`<option value="${PARTLY}" ${selected === PARTLY ? 'selected' : ''}>Nur bis zu einer Folge</option>` : ''}${Array.from({ length: Math.max(count ?? 0, Number(selected) || 0) }, (_, i) => html`
  <option value="${i + 1}" ${i + 1 === selected ? 'selected' : ''}>Staffel ${i + 1}</option>`)}`;

/** Trägt eine Sichtung ein. „Rückgängig“ stellt auch die Watchlist wieder her. people sagt, wer dabei war. */
export async function logViewing(film, body, onChanged, people) {
  const saved = await api.post('/api/diary', { ...body, ...withIds(people), kind: film.kind, tmdb_id: film.tmdb_id });
  toast(`„${film.title}“ steht im Tagebuch.${offeredTo(people)}`, {
    kind: 'ok',
    actionLabel: 'Rückgängig',
    onAction: async () => {
      if (saved.watchlist_id) await api.post(`/api/watchlist/${saved.watchlist_id}/restore`);
      await api.del(`/api/diary/${saved.id}`);
      await onChanged('undone');
    },
  });
  return saved;
}

/**
 * Neue Sichtung oder vorhandener Eintrag (film mit id). offerWatchlist zeigt zusätzlich „Auf die Watchlist“.
 * Wer bei einer Serie nur bis zu einer Folge kam, merkt damit den Stand (siehe position.js), ins Tagebuch kommt nichts.
 * onChanged(was) kommt nach jeder Änderung, was ist 'saved', 'watchlist', 'deleted' oder 'undone'.
 */
export function openViewing({ film, offerWatchlist = false, onChanged }) {
  const isNew = !film.id;
  const isShow = film.kind === 'serie';
  let rating = film.rating ?? null;
  const seenOn = film.watched_on ?? today();
  let when = isDay(seenOn) ? 'tag' : seenOn ? 'jahr' : 'offen';
  const modal = openModal({
    title: isNew ? `${isShow ? 'Serie' : 'Film'} eintragen` : 'Eintrag bearbeiten',
    size: 'small',
    body: html`
      <form class="stack">
        <div class="film-head">${poster(film, 'w342', { quick: false })}<div class="grow"><p class="serif-heading">${film.title}</p><p class="meta-label">${filmInfo({ ...film, season: null })}</p></div></div>
        ${isShow ? html`<div class="field"><label for="season">Was hast du gesehen?</label><select class="select" id="season">${seasonOptions(film.seasons, film.season, isNew)}</select></div>` : ''}
        <div class="stack" data-at hidden></div>
        <div class="stack" data-seen>
          <div class="field"><span class="meta-label" id="when">Wann?</span><div><div class="seg-group" role="group" aria-labelledby="when">${WHEN.map(([key, label]) => html`<button type="button" data-when="${key}">${label}</button>`)}</div></div></div>
          <div class="field" data-for="tag"><label for="watched-on">Gesehen am</label><input class="input" type="date" id="watched-on" required min="1900-01-01" max="${today()}" value="${isDay(seenOn) ? seenOn : today()}"></div>
          <div class="field" data-for="jahr"><label for="watched-year">Ungefähr gesehen</label><select class="select" id="watched-year">${yearOptions(isDay(seenOn) ? seenOn.slice(0, 4) : seenOn)}</select></div>
          <div class="field"><span class="meta-label">Bewertung, freiwillig</span><div data-stars></div></div>
          <div class="field"><label for="note">Notiz, freiwillig</label><input class="input" id="note" maxlength="5000" autocomplete="off" value="${film.note ?? ''}"></div>
        </div>
        ${isNew ? html`<div data-with></div>` : ''}
        <div class="form-actions">
          ${isNew ? '' : html`<button type="button" class="btn btn--danger" data-delete>Löschen</button><button type="button" class="btn" data-share>Teilen</button>`}
          ${isNew && offerWatchlist && !film.watchlist ? html`<button type="button" class="btn" data-later>Auf die Watchlist</button>` : ''}
          ${isNew && offerWatchlist && isShow ? html`<button type="button" class="btn" data-start>Schaue ich gerade</button>` : ''}
          ${isNew && !isShow && !isOwn(film) ? html`<button type="button" class="btn" data-letterboxd title="Hier speichern und gleich in Letterboxd eintragen">Speichern + Letterboxd</button>` : ''}
          <button class="btn btn--primary">Speichern</button>
        </div>
      </form>`,
  });
  const season = $('#season', modal.el);
  const readPeople = isNew ? mountCompanions($('[data-with]', modal.el), film) : () => undefined;
  mountStars($('[data-stars]', modal.el), { value: rating, onChange: (v) => { rating = v; } });

  // „Nur bis zu einer Folge“ tauscht Datum, Sterne und Notiz gegen Staffel, Folge und Minute.
  let at = film;
  let suggested = film.season;
  let readPosition = null;
  const showFields = () => {
    const partly = season.value === PARTLY;
    if (!partly) suggested = Number(season.value) || suggested;
    const box = $('[data-at]', modal.el);
    render(box, partly ? html`${positionFields(at, suggested)}<p class="hint">Die Serie steht dann unter „Schaue ich gerade“, nicht im Tagebuch. Die Minute ist freiwillig.</p>` : html``);
    readPosition = partly ? mountPosition(box, at) : null;
    box.hidden = !partly;
    for (const el of modal.el.querySelectorAll('[data-seen], [data-later], [data-start]')) el.hidden = partly;
    showWhen();
  };
  const showWhen = () => {
    for (const btn of modal.el.querySelectorAll('[data-when]')) btn.setAttribute('aria-pressed', String(btn.dataset.when === when));
    for (const el of modal.el.querySelectorAll('[data-for]')) el.hidden = el.dataset.for !== when;
    $('#watched-on', modal.el).disabled = when !== 'tag' || season?.value === PARTLY; // Ausgeblendet darf es das Speichern nicht aufhalten.
  };
  for (const btn of modal.el.querySelectorAll('[data-when]')) btn.addEventListener('click', () => { when = btn.dataset.when; showWhen(); });
  showWhen();
  season?.addEventListener('change', showFields);

  if (isShow && !film.seasons) {
    // Treffer der Suche nennen weder Staffeln noch Stand. Ohne Antwort bleiben „Ganze Serie“ und die Folge.
    api.get(`/api/titles/serie/${film.tmdb_id}`)
      .then((full) => {
        render(season, seasonOptions(full.seasons, season.value === PARTLY ? PARTLY : Number(season.value) || film.season, isNew));
        at = { ...film, at_season: full.at_season, at_episode: full.at_episode, at_minute: full.at_minute };
        // Schon Getipptes bleibt stehen.
        if (positionText(at) && readPosition && !readPosition().episode) showFields();
      })
      .catch(() => toast('Die Staffeln lassen sich gerade nicht laden.', { kind: 'error' }));
  }

  const run = async (what, work) => {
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
    await onChanged(what);
  };
  const save = (letterboxd) => {
    const people = readPeople();
    if (readPosition) {
      const position = readPosition();
      run('watchlist', async () => {
        await savePosition(film, { ...position, ...withIds(people) });
        toast(`„${film.title}“: Staffel ${position.season}, Folge ${position.episode} gemerkt.${offeredTo(people)}`, { kind: 'ok' });
      });
      return;
    }
    const body = { watched_on: { tag: $('#watched-on', modal.el).value, jahr: $('#watched-year', modal.el).value, offen: '' }[when], rating, note: $('#note', modal.el).value, season: Number(season?.value) || null };
    run('saved', async () => {
      if (!isNew) { await api.put(`/api/diary/${film.id}`, body); return; }
      await logViewing(film, body, onChanged, people);
      if (letterboxd) openLetterboxd(film, body);
    });
  };
  const form = $('form', modal.el);
  form.addEventListener('submit', (e) => { e.preventDefault(); save(false); });
  // Kein Absenden-Knopf: Die Eingabetaste nähme sonst den ersten im Formular, und das wäre dieser.
  $('[data-letterboxd]', modal.el)?.addEventListener('click', () => { if (form.reportValidity()) save(true); });
  $('[data-share]', modal.el)?.addEventListener('click', () => openShare({ ...film, rating, note: $('#note', modal.el).value.trim(), season: Number(season?.value) || null }));
  $('[data-later]', modal.el)?.addEventListener('click', () => run('watchlist', () => addToWatchlist(film)));
  $('[data-start]', modal.el)?.addEventListener('click', () => run('watchlist', () => setStarted(film, true)));
  $('[data-delete]', modal.el)?.addEventListener('click', () => run('deleted', async () => {
    await api.del(`/api/diary/${film.id}`);
    toast('Eintrag gelöscht.', { actionLabel: 'Rückgängig', onAction: async () => { await api.post(`/api/diary/${film.id}/restore`); await onChanged('undone'); } });
  }));
  return modal;
}
