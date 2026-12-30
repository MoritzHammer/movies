// Letterboxd verbinden: Neue Einträge von dort kommen dann von selbst ins Tagebuch.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { focusTitle } from './block.js';

const time = (iso) => new Date(iso).toLocaleString('de-DE', { dateStyle: 'medium', timeStyle: 'short' });
const result = ({ found, new: count }) => {
  if (!found) return 'Verbunden. In deinem öffentlichen Tagebuch steht dort noch nichts.';
  return count ? `${count} ${count === 1 ? 'neuer Eintrag' : 'neue Einträge'} im Tagebuch.` : 'Alles schon im Tagebuch.';
};

const off = html`
  <p class="body-copy">Was du bei Letterboxd einträgst, kommt von selbst in dein Tagebuch. Dein Profil dort muss öffentlich sein.</p>
  <p class="hint">Das gilt ab den letzten rund zehn Einträgen. Ältere holst du mit dem Import.</p>
  <form class="stack" data-connect>
    <div class="field"><label for="letterboxd-name">Dein Name bei Letterboxd</label>
      <input class="input" id="letterboxd-name" required maxlength="100" autocomplete="off" autocapitalize="none" spellcheck="false"></div>
    <div><button class="btn">Verbinden</button></div>
  </form>`;

const on = ({ username, checked_at, problem }) => html`
  <p class="body-copy">Verbunden mit <a class="text-link" href="https://letterboxd.com/${username}/" target="_blank" rel="noopener">${username}</a>. Neue Einträge kommen jede Stunde von selbst.</p>
  ${problem ? html`<div class="alert-box" role="alert">${problem} Der nächste Versuch läuft von selbst.</div>` : ''}
  ${checked_at ? html`<p class="hint">Zuletzt abgeglichen: ${time(checked_at)}</p>` : ''}
  <div class="row"><button type="button" class="btn" data-sync>Jetzt abgleichen</button><button type="button" class="btn" data-disconnect>Trennen</button></div>`;

export const letterboxdBlock = { id: 'sec-letterboxd', title: 'Letterboxd verbinden', fold: true, render: mountLetterboxd };

async function mountLetterboxd(host, { signal }) {
  const el = $('.stack', render(host, html`<div class="stack"></div>`));
  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    let state;
    try {
      state = await api.get('/api/letterboxd', { signal });
    } catch (err) {
      if (!signal.aborted) render(el, html`<div class="alert-box" role="alert">${err.message}</div>`);
      return;
    }
    render(el, state.username ? on(state) : off);
    $('[data-connect]', el)?.addEventListener('submit', (e) => {
      e.preventDefault();
      connect($('#letterboxd-name', el).value, $('button', e.currentTarget));
    });
    $('[data-sync]', el)?.addEventListener('click', (e) => connect(state.username, e.currentTarget));
    $('[data-disconnect]', el)?.addEventListener('click', (e) => disconnect(state.username, e.currentTarget));
  };
  const reload = async () => {
    await load();
    if (!signal.aborted) focusTitle(el);
  };
  const connect = async (username, btn) => {
    btn.disabled = true;
    try {
      toast(result(await api.put('/api/letterboxd', { username })), { kind: 'ok' });
    } catch (err) {
      toast(err.message, { kind: 'error' });
      // Ein falscher Name bleibt zum Verbessern stehen.
      if (err.status === 400) { btn.disabled = false; return; }
    }
    await reload();
  };
  const disconnect = async (username, btn) => {
    btn.disabled = true;
    try {
      await api.del('/api/letterboxd');
      toast('Getrennt. Deine Einträge bleiben.', { actionLabel: 'Rückgängig', onAction: async () => { await api.put('/api/letterboxd', { username }); await load(); } });
    } catch (err) {
      toast(err.message, { kind: 'error' });
    }
    await reload();
  };
  await load();
}
