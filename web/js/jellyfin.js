// Jellyfin mit dem eigenen Konto verbinden. Das Passwort geht einmal zum Anmelden durch und wird nicht gespeichert.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { focusTitle } from './block.js';

/** Was von der Watchlist es dort gibt, mit Schlüsseln wie „film/949“. */
export async function loadJellyfin(signal) {
  const { connected, titles, problem } = await api.get('/api/jellyfin/watchlist', { signal });
  return { connected, problem, titles: new Set(titles.map((t) => `${t.kind}/${t.tmdb_id}`)) };
}

const count = (n, one, many) => `${n.toLocaleString('de-DE')} ${n === 1 ? one : many}`;
const stock = ({ films, shows }) => `${count(films, 'Film', 'Filme')} und ${count(shows, 'Serie', 'Serien')}`;

const off = html`
  <p class="body-copy">Melde dich mit deinem eigenen Konto an. Dann siehst du auf der Watchlist, was es dort gibt, und Geschautes kommt als Vorschlag zum Bewerten.</p>
  <form class="stack" data-connect>
    <div class="field"><label for="jellyfin-name">Dein Name bei Jellyfin</label>
      <input class="input" id="jellyfin-name" required maxlength="100" autocomplete="off" autocapitalize="none" spellcheck="false"></div>
    <div class="field"><label for="jellyfin-password">Passwort</label>
      <input class="input" id="jellyfin-password" type="password" maxlength="200" autocomplete="off"></div>
    <p class="hint">Movies liest dort nur und speichert dein Passwort nicht.</p>
    <div><button class="btn">Verbinden</button></div>
  </form>`;

const on = (state) => html`
  <p class="body-copy">Verbunden als ${state.name}.${state.library_at ? ` Dort gibt es ${stock(state)}.` : ''}</p>
  ${state.library_at ? html`<p class="hint">Stand ${new Date(state.library_at).toLocaleString('de-DE', { dateStyle: 'medium', timeStyle: 'short' })}, wird einmal am Tag erneuert.</p>` : ''}
  <div class="row"><button type="button" class="btn" data-sync>Jetzt abgleichen</button><button type="button" class="btn" data-disconnect>Trennen</button></div>`;

export const jellyfinBlock = { id: 'sec-jellyfin', title: 'Jellyfin', render: mountJellyfin };

/** Ohne eingerichtetes Jellyfin gibt es den Block nicht. */
async function mountJellyfin(el, { signal }) {
  let state;
  el.closest('.panel').hidden = true;
  const draw = (focus) => {
    if (signal.aborted) return;
    el.closest('.panel').hidden = !state;
    if (!state) return;
    render(el, html`<div class="stack">
      ${state.problem ? html`<div class="alert-box" role="alert">${state.problem}</div>` : ''}
      ${state.name && !state.expired ? on(state) : off}</div>`);
    if (focus) focusTitle(el);
    $('[data-connect]', el)?.addEventListener('submit', (e) => {
      e.preventDefault();
      const body = { username: $('#jellyfin-name', el).value, password: $('#jellyfin-password', el).value };
      act($('button', e.currentTarget), () => api.post('/api/jellyfin', body), 'Verbunden.');
    });
    $('[data-sync]', el)?.addEventListener('click', (e) => act(e.currentTarget, () => api.post('/api/jellyfin/sync'), 'Abgeglichen.'));
    $('[data-disconnect]', el)?.addEventListener('click', (e) => act(e.currentTarget, async () => { await api.del('/api/jellyfin'); return {}; }, 'Getrennt. Deine Einträge bleiben.'));
  };
  const act = async (btn, run, done) => {
    btn.disabled = true;
    try {
      state = await run();
      if (!state.problem) toast(done, { kind: 'ok' });
      draw(true);
    } catch (err) {
      // Name und Passwort bleiben zum Verbessern stehen.
      btn.disabled = false;
      toast(err.message, { kind: 'error' });
    }
  };
  try {
    state = await api.get('/api/jellyfin', { signal });
  } catch {
    return;
  }
  draw(false);
}
