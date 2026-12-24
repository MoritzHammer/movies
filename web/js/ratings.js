// Bewertungen anderer: TMDB steht bei den Angaben, IMDb und Rotten Tomatoes holt der Server über OMDb.
import { api } from '/kit/js/api.js';
import { html } from '/kit/js/dom.js';
import { decimal, tmdbRating } from './film.js';

/** Lädt nach, damit die Seite nicht auf OMDb wartet. Ohne Antwort fehlen die Werte einfach. */
export const loadRatings = (film, signal) => api.get(`/api/titles/${film.kind}/${film.tmdb_id}/ratings`, { signal }).catch(() => ({}));

export const ratingsLine = (film, { imdb, rotten_tomatoes: tomatoes, hint } = {}) => html`${[
  tmdbRating(film),
  imdb != null && `IMDb ${decimal(imdb)}`,
  tomatoes != null && `Rotten Tomatoes ${tomatoes} %`,
  hint,
].filter(Boolean).map((text) => html`<span>${text}</span>`)}`;
