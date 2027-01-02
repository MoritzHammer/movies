// Seite für einen Gast ohne Anmeldung, unter /ext/film/{token}. Sie darf nur laden, was unter /kit und /ext liegt.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState, posterShapes } from '/kit/js/shapes.js';
import { mountRound } from './round-ui.js';

const root = $('#view-root');
const base = location.pathname.replace(/\/$/, '');

const gone = (err) => render(root, html`<h1 class="section-title">Was schauen wir?</h1>${emptyState({
  title: err.status === 404 ? 'Diese Suche ist vorbei' : 'Die Seite lädt nicht',
  text: err.status === 404 ? 'Lass dir einen neuen Link schicken.' : err.message,
})}`);

document.addEventListener('error', (e) => { if (e.target.matches?.('.poster img')) render(e.target.parentElement, posterShapes(e.target.parentElement.dataset.title)); }, true);

mountRound(root, {
  signal: new AbortController().signal,
  over: gone,
  client: {
    get: () => api.get(`${base}/stand`),
    genres: (body) => api.put(`${base}/genres`, body),
    draw: () => api.post(`${base}/draw`),
    vote: (body) => api.put(`${base}/vote`, body),
    stop: (stopped) => api.put(`${base}/stop`, { stopped }),
  },
}).catch(gone);
