// Aufräumen: Gesehenes ohne Sterne, eins nach dem anderen bewerten, vormerken oder entfernen.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { mountStars } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { filmFacts, filmLink, poster } from './film.js';
import { saveEntry } from './status.js';

const WAIT = 1500; // So lange bleibt Zeit für den zweiten Tipp, der einen halben Stern abzieht.
const longDate = (iso) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', { dateStyle: 'long' });
const nameOf = (film) => (film.season ? `${film.title}, Staffel ${film.season}` : film.title);
const DONE = { watchlist: 'ist vorgemerkt.', removed: 'ist entfernt.' };

/** Jeder Film, jede Serie und jede Staffel ohne Sterne einmal, mit dem neuesten Eintrag. entries kommt mit dem Neuesten zuerst. */
export function unratedTitles(entries) {
  const keyOf = (e) => [e.kind, e.tmdb_id, e.season].join();
  const rated = new Set(entries.filter((e) => e.rating).map(keyOf));
  const titles = new Map();
  for (const e of entries) if (!rated.has(keyOf(e)) && !titles.has(keyOf(e))) titles.set(keyOf(e), e);
  return [...titles.values()];
}

export async function tidyView({ root, signal, onLeave }) {
  const open = unratedTitles(await api.get('/api/diary', { signal }));
  const total = open.length;
  const moved = []; // Vorgemerktes und Entferntes, das Neueste zuletzt. Es steht nicht mehr in open.
  let at = 0;
  let timer;
  let busy = false;
  let queue = Promise.resolve();
  onLeave(() => clearTimeout(timer));

  const go = (next) => {
    clearTimeout(timer);
    if (signal.aborted) return;
    at = next;
    draw();
    // Nach dem Weitertippen steht der Fokus wieder auf den Sternen, am Ende auf der Überschrift.
    ($('[data-star]', root) ?? $('h1', root)).focus({ preventScroll: true });
  };

  /** Sofort gespeichert, der Reihe nach, damit bei schnellem Tippen der letzte Stand gilt. */
  const rate = (film, rating) => {
    if (busy) return;
    const before = film.rating;
    film.rating = rating;
    queue = queue.then(() => saveEntry(film, { rating })).catch((err) => {
      film.rating = before;
      toast(`„${film.title}“: ${err.message}`, { kind: 'error' });
    });
    clearTimeout(timer);
    if (rating) timer = setTimeout(go, WAIT, at + 1);
    $('[data-next]', root).textContent = rating ? 'Weiter' : 'Überspringen';
  };

  /** Vorher Getipptes ist gespeichert, bevor work läuft. Bis dahin zählt kein weiterer Tipp. */
  const change = async (work) => {
    if (busy) return;
    busy = true;
    clearTimeout(timer);
    try {
      await queue;
      await work();
    } catch (err) {
      toast(err.message, { kind: 'error' });
    } finally {
      busy = false;
    }
  };
  const url = (film) => `/api/titles/${film.kind}/${film.tmdb_id}/mine/tidy`;

  /** where ist 'watchlist' oder 'removed'. Der Titel verschwindet aus der Reihe, „Rückgängig“ holt ihn zurück. */
  const move = (film, where) => change(async () => {
    const done = await api.post(url(film), { season: film.season, watchlist: where === 'watchlist' });
    const index = open.indexOf(film);
    open.splice(index, 1);
    moved.push({ film, where, done, index });
    go(index);
  });
  const undo = () => change(async () => {
    const { film, done, index } = moved.at(-1);
    await api.post(`${url(film)}/undo`, done);
    moved.pop();
    open.splice(index, 0, film);
    go(index);
  });
  const count = (where) => moved.filter((m) => m.where === where).length;

  const summary = () => [
    [open.filter((f) => f.rating).length, 'bewertet'], [count('watchlist'), 'auf der Watchlist'], [count('removed'), 'entfernt'], [open.filter((f) => !f.rating).length, 'übersprungen'],
  ].filter(([n]) => n).map(([n, what]) => `${n} ${what}`).join(', ');

  function draw() {
    const film = open[at];
    const last = moved.at(-1);
    // Unter den Knöpfen statt als Meldung: Die läge am Handy über den Knöpfen für den nächsten Titel.
    const undoLine = last ? html`<div class="row"><span class="meta-label" data-last>„${nameOf(last.film)}“ ${DONE[last.where]}</span><button type="button" class="btn" data-undo>Rückgängig</button></div>` : '';
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">Aufräumen</h1>${film ? html`<span class="meta-label" role="status">${at + 1} von ${open.length}</span>` : ''}</div>
      ${film ? html`<div class="tidy">
        <a class="tidy-poster" href="${filmLink(film)}" aria-label="Zur Seite von ${film.title}">${poster(film, 'w500')}</a>
        <div class="stack stack--tight"><h2 class="serif-heading">${film.title}</h2><p class="meta-label">${filmFacts(film)}</p><p class="meta-label">Gesehen am ${longDate(film.watched_on)}</p></div>
        <div data-stars></div>
        <div class="row"><button type="button" class="btn" data-move="watchlist" title="Als ungesehen auf die Watchlist">Ungesehen, auf Watchlist</button><button type="button" class="btn btn--danger" data-move="removed">Entfernen</button></div>
        <div class="row">${at ? html`<button type="button" class="btn" data-back>Zurück</button>` : ''}<button type="button" class="btn" data-next>${film.rating ? 'Weiter' : 'Überspringen'}</button></div>
        ${undoLine}
      </div>` : emptyState({
        title: total ? 'Das war alles' : 'Alles hat Sterne',
        text: total ? `${summary()}.${open.some((f) => !f.rating) ? ' Übersprungenes kommt beim nächsten Mal wieder.' : ''}` : 'Du hast alles bewertet, was du gesehen hast.',
        action: html`<a class="btn" href="#/">Zur Sammlung</a>${undoLine}`,
      })}`);
    $('[data-undo]', root)?.addEventListener('click', undo);
    if (!film) return;
    mountStars($('[data-stars]', root), { value: film.rating ?? null, onChange: (rating) => rate(film, rating) });
    for (const btn of root.querySelectorAll('[data-move]')) btn.addEventListener('click', () => move(film, btn.dataset.move));
    $('[data-back]', root)?.addEventListener('click', () => { if (!busy) go(at - 1); });
    $('[data-next]', root).addEventListener('click', () => { if (!busy) go(at + 1); });
  }
  draw();
}
