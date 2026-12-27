// Besetzung und Regie: die Liste auf der Seite eines Titels und die Seite einer Person mit dem, was man von ihr kennt und was noch fehlt.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { filmLink, poster } from './film.js';

const FIRST = 6; // So viele stehen ohne „Alle“ da.
const FIRST_FILMS = 12;
let expanded; // Person, deren Filme alle da stehen. Bleibt so nach dem Schnellmenü und beim Zurückgehen.
const ROLES = { regie: 'Regie', idee: 'Serienidee' };
export const personLink = (person) => `#/person/${person.id}`;
const photo = (person, size) => poster({ title: person.name, poster: person.photo }, size);

/** Wer Regie führt und mitspielt, steht nur einmal da. */
function merge(people) {
  const all = new Map();
  for (const p of people) {
    const role = ROLES[p.role] ?? p.character;
    const known = all.get(p.id);
    if (known) known.roles.push(role);
    else all.set(p.id, { ...p, roles: [role] });
  }
  return [...all.values()];
}

const row = (p) => html`<li><a class="person" href="${personLink(p)}">${photo(p, 'w154')}<span class="film-main"><span class="list-row-title">${p.name}</span><span class="meta-label">${[...new Set(p.roles)].filter(Boolean).join(', ')}</span></span></a></li>`;

export function peopleList(el, film) {
  const people = merge(film.people);
  const draw = (all) => {
    const shown = all ? people : people.slice(0, FIRST);
    render(el, html`<h2 class="shelf-title">${film.kind === 'film' ? 'Regie und Besetzung' : 'Besetzung'}</h2>
      <ul class="people">${shown.map(row)}</ul>
      ${shown.length < people.length ? html`<div><button type="button" class="btn" data-all>Alle ${people.length} anzeigen</button></div>` : ''}`);
    $('[data-all]', el)?.addEventListener('click', () => { draw(true); el.querySelectorAll('.person')[FIRST].focus(); });
  };
  draw(false);
}

const card = (t) => html`
  <li><a href="${filmLink(t)}"><span class="visually-hidden">${t.title}${t.character ? `, als ${t.character}` : ''}</span>${poster(t, 'w342', t.title)}${t.rating ? html`<span class="badge badge--mark">${starsText(t.rating)}</span>` : ''}</a></li>`;

const shelf = (title, list) => (list.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">${title}</h2><ul class="wall">${list.map(card)}</ul></section>` : '');

/** Filme, die weder gesehen noch vorgemerkt sind. Kommen von TMDB, ohne bleibt der Rest der Seite lesbar. */
async function unsavedFilms(el, id, signal) {
  const title = html`<h2 class="shelf-title">Noch nicht gespeichert</h2>`;
  let films;
  try {
    films = await api.get(`/api/people/${id}/films`, { signal });
  } catch (err) {
    if (!signal.aborted) render(el, html`${title}<p class="meta-label" role="status">${err.message}</p>`);
    return;
  }
  const draw = () => {
    const shown = expanded === id ? films : films.slice(0, FIRST_FILMS);
    render(el, films.length ? html`${title}<ul class="wall">${shown.map(card)}</ul>
      ${shown.length < films.length ? html`<div><button type="button" class="btn" data-all>Alle ${films.length} anzeigen</button></div>` : ''}` : html``);
    $('[data-all]', el)?.addEventListener('click', () => { expanded = id; draw(); el.querySelectorAll('.wall a')[FIRST_FILMS].focus(); });
  };
  draw();
}

export async function personView({ root, params, signal }) {
  const { name, photo: image, titles } = await api.get(`/api/people/${params.id}`, { signal });
  const seen = titles.filter((t) => t.seen);
  render(root, html`
    <div class="person-head">${photo({ name, photo: image }, 'w342')}<div class="stack stack--tight"><h1 class="serif-heading" tabindex="-1">${name}</h1>
      <p class="meta-label">${seen.length ? `${seen.length} Titel gesehen` : 'Noch nichts gesehen'}</p></div></div>
    <div class="stack stack--loose">${shelf('Gesehen', seen)}${shelf('Auf deiner Watchlist', titles.filter((t) => !t.seen))}
      ${titles.length ? '' : html`<div class="state-box"><h2 class="panel-title">Noch nichts dabei</h2><p class="body-copy">Hier steht, was du mit ${name} gesehen oder vorgemerkt hast.</p></div>`}
      <section class="stack stack--tight" data-unsaved></section></div>`);
  await unsavedFilms($('[data-unsaved]', root), params.id, signal);
}
