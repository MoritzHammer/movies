// „Meine Streamingdienste“: Auswahl der eigenen Dienste und was von der Watchlist dort läuft.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { loadJellyfin } from './jellyfin.js';

// So viele stehen ohne Suche da, mehr Knöpfe wären zu viel auf einen Blick. Gewählte stehen immer da.
const FIRST = { paid: 8, free: 5 };
const FOUND = 12;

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

export const servicesBlock = { id: 'sec-dienste', title: 'Streaming', hint: 'Tippe an, was du hast. Auf der Watchlist siehst du dann, was dort gerade läuft.', render: mountServices };

// TMDB sagt nicht, was ein Dienst kostet, deshalb steht es hier für die bekannten. Bei allen anderen steht nichts.
const FREE = ['ardmediathek', 'zdf', 'arte', '3sat', 'joyn', 'plutotv', 'netzkino', 'plex', 'plexchannel', 'filmzie', 'justwatchtv', 'youtube', 'youtubefree'];
const PARTLY = ['rtl', 'rakutentv'];
const PAID = ['netflix', 'amazonprimevideo', 'disneyplus', 'wow', 'joynplus', 'paramountplus', 'appletvplus', 'hbomax', 'mubi', 'crunchyroll', 'magentatv', 'skygo', 'youtubepremium'];

function costOf({ name }) {
  const key = name.toLowerCase().replace(/[^a-z0-9]/g, '');
  if (FREE.includes(key)) return 'Gratis';
  if (PARTLY.includes(key)) return 'Teils gratis';
  // Zusatzkanäle wie „MUBI Amazon Channel“ kosten immer.
  return PAID.includes(key) || key.endsWith('channel') ? 'Abo' : '';
}

const isFree = (service) => ['Gratis', 'Teils gratis'].includes(costOf(service));

/**
 * Kacheln zum Antippen, Gratis-Dienste unter eigener Überschrift, dazu eine Suche. after steht unter der Suche, onToggle(undo) kommt nach jedem Antippen.
 * name unterscheidet die Felder, denn die erste Frage kann über den Einstellungen liegen.
 */
export function mountPicker(root, all, { name, after = '', onToggle }) {
  // Die Reihenfolge bleibt beim Antippen stehen, damit nichts unter dem Finger wegrutscht.
  const pick = (list, count) => { const mine = list.filter((s) => s.chosen); return [...mine, ...list.filter((s) => !s.chosen)].slice(0, Math.max(count, mine.length)); };
  const first = [...pick(all.filter((s) => !isFree(s)), FIRST.paid), ...pick(all.filter(isFree), FIRST.free)];
  render(root, html`
    <div class="stack">
      <div class="stack" data-first></div>
      <div class="field"><label for="${name}">Nicht dabei?</label><input class="input" id="${name}" type="search" autocomplete="off" maxlength="60" placeholder="Dienst suchen"></div>
      <p class="visually-hidden" role="status"></p>
      <ul class="services" data-found></ul>
      ${after}
    </div>`);

  const input = $('input', root);
  const draw = () => {
    const button = (s) => html`<li><button type="button" class="service" data-service="${all.indexOf(s)}" aria-pressed="${s.chosen}">${logo(s)}<span><span>${s.name}</span>${costOf(s) ? html`<small class="service-cost">${costOf(s)}</small>` : ''}</span></button></li>`;
    const q = input.value.trim().toLowerCase();
    const found = q ? all.filter((s) => !first.includes(s) && s.name.toLowerCase().includes(q)).slice(0, FOUND) : [];
    const moreFree = all.filter((s) => isFree(s) && !first.includes(s)).length;
    render($('[data-first]', root), html`${[['Abo und andere', first.filter((s) => !isFree(s))], ['Gratis', first.filter(isFree)]].filter(([, list]) => list.length)
      .map(([title, list]) => html`<div class="stack stack--tight"><h3 class="meta-label">${title}</h3><ul class="services">${list.map(button)}</ul>${title === 'Gratis' && moreFree ? html`<div><button type="button" class="btn" data-more-free>${moreFree === 1 ? '1 weiterer Gratis-Dienst' : `${moreFree} weitere Gratis-Dienste`}</button></div>` : ''}</div>`)}`);
    render($('[data-found]', root), html`${found.map(button)}`);
    $('[role="status"]', root).textContent = q ? (found.length === 1 ? '1 Dienst gefunden' : `${found.length} Dienste gefunden`) : '';
  };
  input.addEventListener('input', draw);
  root.addEventListener('click', (e) => {
    if (e.target.closest('[data-more-free]')) {
      const more = all.filter((s) => isFree(s) && !first.includes(s));
      first.push(...more);
      draw();
      $(`[data-service="${all.indexOf(more[0])}"]`, root).focus({ preventScroll: true });
      return;
    }
    const index = e.target.closest('[data-service]')?.dataset.service;
    if (!index) return;
    const service = all[index];
    const toggle = () => { service.chosen = !service.chosen; draw(); };
    // Gesuchtes rutscht nach oben zu den anderen, sonst sieht man nicht, dass es schon gewählt ist.
    if (!first.includes(service)) { first.push(service); input.value = ''; }
    toggle();
    $(`[data-service="${index}"]`, root).focus({ preventScroll: true });
    onToggle(toggle);
  });
  draw();
}

export const saveServices = (all) => api.put('/api/streaming/services', { ids: all.filter((s) => s.chosen).flatMap((s) => s.ids) });

async function mountServices(root, { signal }) {
  const [all, iptv] = await Promise.all([api.get('/api/streaming/services', { signal }), api.get('/api/iptv', { signal }).catch(() => null)]);
  let queue = Promise.resolve();
  mountPicker(root, all, {
    name: 'service-search',
    after: html`
      <p class="hint">Es zählt, was im Abo oder kostenlos läuft, nicht Leihen und Kaufen. Angaben für Deutschland von ${justWatch}, über TMDB.</p>
      ${iptv ? iptvHint(iptv) : ''}
      <div><a class="btn" href="#/?status=watchlist&dienste=1">Zur Watchlist</a></div>`,
    // Der Reihe nach, damit bei schnellem Tippen der letzte Stand gilt.
    onToggle: (undo) => { queue = queue.then(() => saveServices(all)).catch((err) => { undo(); toast(err.message, { kind: 'error' }); }); },
  });
}
