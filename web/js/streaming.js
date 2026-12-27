// „Meine Streamingdienste“: Auswahl der eigenen Dienste und was von der Watchlist dort läuft.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { loadJellyfin, mountJellyfin } from './jellyfin.js';

const FIRST = 12; // So viele stehen ohne Suche da.

/** Was der Server zuletzt beim IPTV-Anbieter gefunden hat. */
const iptvHint = ({ fetched_at: at, films, shows, problem }) => html`<p class="hint">${[
  problem && `IPTV: ${problem}`,
  at ? `IPTV: ${films.toLocaleString('de-DE')} ${films === 1 ? 'Film' : 'Filme'} und ${shows.toLocaleString('de-DE')} ${shows === 1 ? 'Serie' : 'Serien'}, Stand ${new Date(at).toLocaleDateString('de-DE')}.` : !problem && 'IPTV: Die Titelliste wird gerade geholt.',
].filter(Boolean).join(' ')}</p>`;

/** Schlüssel „film/949“ zu den eigenen Diensten, bei denen der Titel läuft. */
export async function loadStreaming(signal) {
  const { chosen, titles, problem } = await api.get('/api/streaming', { signal });
  return { chosen, problem, titles: new Map(titles.map((t) => [`${t.kind}/${t.tmdb_id}`, t.services])) };
}

/** Die Watchlist und was davon noch nicht angefangen ist und bei den eigenen Diensten, IPTV oder Jellyfin läuft. places nennt, wo. */
export async function loadShelf(signal) {
  const [list, streaming, jellyfin] = await Promise.all([
    api.get('/api/watchlist', { signal }), loadStreaming(signal),
    loadJellyfin(signal).catch(() => ({ connected: false, titles: new Set() })),
  ]);
  const places = ({ kind, tmdb_id: id }) => [...(jellyfin.titles.has(`${kind}/${id}`) ? [{ name: 'Jellyfin', logo: null }] : []), ...(streaming.titles.get(`${kind}/${id}`) ?? [])];
  const problems = [streaming.problem, jellyfin.problem].filter(Boolean);
  return {
    list, places,
    films: list.filter((f) => !f.started && !f.state && places(f).length),
    chosen: streaming.chosen || jellyfin.connected,
    problem: problems.length ? `${problems.join(' ')} Einige Angaben fehlen oder sind älter.` : null,
  };
}

export const logo = (service) => (service.logo ? html`<img src="https://image.tmdb.org/t/p/w92${service.logo}" alt="" loading="lazy" decoding="async">` : '');

export const justWatch = html`<a class="text-link" href="https://www.justwatch.com/de" target="_blank" rel="noopener">JustWatch</a>`;

export async function servicesView({ root, signal }) {
  const [all, iptv] = await Promise.all([api.get('/api/streaming/services', { signal }), api.get('/api/iptv', { signal }).catch(() => null)]);
  // Die Reihenfolge bleibt beim Antippen stehen, damit nichts unter dem Finger wegrutscht.
  const first = [...all.filter((s) => s.chosen), ...all.filter((s) => !s.chosen)].slice(0, Math.max(FIRST, all.filter((s) => s.chosen).length));
  let queue = Promise.resolve();

  render(root, html`
    <div class="page-head"><h1 class="section-title" tabindex="-1">Meine Dienste</h1></div>
    <div class="stack">
      <p class="body-copy">Tippe an, was du hast. Auf der Watchlist siehst du dann, was dort gerade läuft.</p>
      <ul class="services" data-first></ul>
      <div class="field"><label for="service-search">Nicht dabei?</label><input class="input" id="service-search" type="search" autocomplete="off" maxlength="60" placeholder="Dienst suchen"></div>
      <p class="visually-hidden" role="status"></p>
      <ul class="services" data-found></ul>
      <p class="hint">Es zählt, was im Abo oder kostenlos läuft, nicht Leihen und Kaufen. Angaben für Deutschland von ${justWatch}, über TMDB.</p>
      ${iptv ? iptvHint(iptv) : ''}
      <div><a class="btn" href="#/?status=watchlist&dienste=1">Zur Watchlist</a></div>
      <div data-jellyfin></div>
    </div>`);

  const input = $('#service-search', root);
  const draw = () => {
    const button = (s) => html`<li><button type="button" class="service" data-service="${all.indexOf(s)}" aria-pressed="${s.chosen}">${logo(s)}<span>${s.name}</span></button></li>`;
    const q = input.value.trim().toLowerCase();
    const found = q ? all.filter((s) => !first.includes(s) && s.name.toLowerCase().includes(q)).slice(0, FIRST) : [];
    render($('[data-first]', root), html`${first.map(button)}`);
    render($('[data-found]', root), html`${found.map(button)}`);
    $('[role="status"]', root).textContent = q ? (found.length === 1 ? '1 Dienst gefunden' : `${found.length} Dienste gefunden`) : '';
  };
  input.addEventListener('input', draw);
  root.addEventListener('click', (e) => {
    const index = e.target.closest('[data-service]')?.dataset.service;
    if (!index) return;
    const service = all[index];
    service.chosen = !service.chosen;
    draw();
    $(`[data-service="${index}"]`, root).focus({ preventScroll: true });
    // Der Reihe nach, damit bei schnellem Tippen der letzte Stand gilt.
    queue = queue.then(() => api.put('/api/streaming/services', { ids: all.filter((s) => s.chosen).flatMap((s) => s.ids) })).catch((err) => {
      service.chosen = !service.chosen;
      if (!signal.aborted) draw();
      toast(err.message, { kind: 'error' });
    });
  });
  draw();
  mountJellyfin($('[data-jellyfin]', root), { signal });
}
