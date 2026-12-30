// „Kommende Starts“: Filme der Watchlist und neue Staffeln, dazu die Nachricht über ntfy.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { toast } from '/kit/js/ui.js';
import { filmLink, poster } from './film.js';

const format = (iso, options) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', options);
const WHAT = { kino: 'Kinostart', digital: 'Zum Streamen oder Kaufen', start: 'Erster Start weltweit' };

const row = (s) => html`
  <li><a class="list-row" href="${filmLink(s)}">
    <span class="visually-hidden">${format(s.day, { dateStyle: 'full' })}</span>
    <span class="diary-day" aria-hidden="true"><span class="big-number">${Number(s.day.slice(8))}</span><span class="meta-label">${format(s.day, { weekday: 'short' })}</span></span>
    ${poster(s)}
    <span class="grow film-main"><span class="list-row-title">${s.title}</span><span class="meta-label">${s.season ? `Staffel ${s.season}` : WHAT[s.what]}</span></span>
  </a></li>`;

function byMonth(starts) {
  const groups = new Map();
  for (const s of starts) {
    const name = format(s.day, { month: 'long', year: 'numeric' });
    groups.set(name, [...(groups.get(name) ?? []), s]);
  }
  return [...groups];
}

const noServer = html`<p class="body-copy">Auf Wunsch kommt am Starttag eine Nachricht. Dafür fehlt noch <strong>NTFY_URL</strong> in der .env auf dem Server.</p>`;
const off = html`
  <p class="body-copy">Am Starttag kommt eine Nachricht über ntfy. Abonniere dafür in der ntfy-App ein Thema und trag es hier ein.</p>
  <form class="stack" data-connect>
    <div class="field"><label for="ntfy-topic">Dein Thema bei ntfy</label>
      <input class="input" id="ntfy-topic" required maxlength="64" pattern="[A-Za-z0-9_\\-]+" title="Buchstaben ohne Umlaute, Ziffern, - und _" autocomplete="off" autocapitalize="none" spellcheck="false"></div>
    <div><button class="btn">Einschalten</button></div>
  </form>`;
const on = (topic) => html`
  <p class="body-copy">Am Starttag kommt eine Nachricht an <strong>${topic}</strong>.</p>
  <div class="row"><button type="button" class="btn" data-test>Probe schicken</button><button type="button" class="btn" data-disconnect>Ausschalten</button></div>`;

async function mountNotices(el, signal) {
  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    let state;
    try {
      state = await api.get('/api/notices', { signal });
    } catch (err) {
      if (!signal.aborted) render(el, html`<p class="body-copy">${err.message}</p>`);
      return;
    }
    render(el, state.topic ? on(state.topic) : state.available ? off : noServer);
    $('[data-connect]', el)?.addEventListener('submit', (e) => { e.preventDefault(); connect($('#ntfy-topic', el).value, $('button', e.currentTarget)); });
    $('[data-test]', el)?.addEventListener('click', (e) => connect(state.topic, e.currentTarget));
    $('[data-disconnect]', el)?.addEventListener('click', (e) => run(e.currentTarget, async () => {
      await api.del('/api/notices');
      toast('Ausgeschaltet.', { actionLabel: 'Rückgängig', onAction: async () => { await api.put('/api/notices', { topic: state.topic }); await load(); } });
    }));
  };
  const run = async (btn, work) => {
    btn.disabled = true;
    try {
      await work();
    } catch (err) {
      toast(err.message, { kind: 'error' });
      btn.disabled = false;
      return;
    }
    await load();
    if (!signal.aborted) $('#notice-title')?.focus({ preventScroll: true });
  };
  // Der Server schickt immer erst eine Probe.
  const connect = (topic, btn) => run(btn, async () => {
    await api.put('/api/notices', { topic });
    toast('Probe ist unterwegs. Schau auf dein Handy.', { kind: 'ok' });
  });
  await load();
}

export async function upcomingView({ root, signal }) {
  const starts = await api.get('/api/upcoming', { signal });
  render(root, html`
    <div class="page-head"><h1 class="section-title" tabindex="-1">Kommende Starts</h1></div>
    <div class="stack stack--loose narrow">
      ${starts.length ? byMonth(starts).map(([name, list]) => html`<section class="stack stack--tight"><h2 class="shelf-title">${name}</h2><ul class="list">${list.map(row)}</ul></section>`)
        : emptyState({ title: 'Noch kein Termin', text: 'Hier steht, wann Filme deiner Watchlist und neue Staffeln deiner Serien starten.', action: html`<a class="btn" href="#/entdecken">Filme entdecken</a>` })}
      <section class="panel stack" aria-labelledby="notice-title"><h2 class="panel-title" id="notice-title" tabindex="-1">Nachricht aufs Handy</h2><div class="stack" data-notices></div></section>
    </div>`);
  await mountNotices($('[data-notices]', root), signal);
}
