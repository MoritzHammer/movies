// Bewertungen nachholen: Gesehenes ohne Sterne, eins nach dem anderen.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { mountStars } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { filmFacts, filmLink, poster } from './film.js';
import { saveEntry } from './status.js';

const WAIT = 1500; // So lange bleibt Zeit für den zweiten Tipp, der einen halben Stern abzieht.
const longDate = (iso) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', { dateStyle: 'long' });

/** Jeder Film, jede Serie und jede Staffel ohne Sterne einmal, mit dem neuesten Eintrag. entries kommt mit dem Neuesten zuerst. */
export function unratedTitles(entries) {
  const keyOf = (e) => [e.kind, e.tmdb_id, e.season].join();
  const rated = new Set(entries.filter((e) => e.rating).map(keyOf));
  const titles = new Map();
  for (const e of entries) if (!rated.has(keyOf(e)) && !titles.has(keyOf(e))) titles.set(keyOf(e), e);
  return [...titles.values()];
}

export async function catchUpView({ root, signal, onLeave }) {
  const open = unratedTitles(await api.get('/api/diary', { signal }));
  let at = 0;
  let timer;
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

  function draw() {
    const film = open[at];
    const done = open.filter((f) => f.rating).length;
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">Nachholen</h1>${film ? html`<span class="meta-label" role="status">${at + 1} von ${open.length}</span>` : ''}</div>
      ${film ? html`<div class="catchup">
        <a class="catchup-poster" href="${filmLink(film)}" aria-label="Zur Seite von ${film.title}">${poster(film, 'w500')}</a>
        <div class="stack stack--tight"><h2 class="serif-heading">${film.title}</h2><p class="meta-label">${filmFacts(film)}</p><p class="meta-label">Gesehen am ${longDate(film.watched_on)}</p></div>
        <div data-stars></div>
        <div class="row">${at ? html`<button type="button" class="btn" data-back>Zurück</button>` : ''}<button type="button" class="btn" data-next>${film.rating ? 'Weiter' : 'Überspringen'}</button></div>
      </div>` : html`<div class="state-box"><h2 class="panel-title">${open.length ? 'Das war alles' : 'Alles hat Sterne'}</h2>
        <p class="body-copy">${open.length ? `${done} von ${open.length} bewertet. Übersprungenes kommt beim nächsten Mal wieder.` : 'Du hast alles bewertet, was du gesehen hast.'}</p>
        <a class="btn" href="#/bewertungen">Deine Bewertungen</a></div>`}`);
    if (!film) return;
    mountStars($('[data-stars]', root), { value: film.rating ?? null, onChange: (rating) => rate(film, rating) });
    $('[data-back]', root)?.addEventListener('click', () => go(at - 1));
    $('[data-next]', root).addEventListener('click', () => go(at + 1));
  }
  draw();
}
