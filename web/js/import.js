// Import aus IMDb und Letterboxd mit Vorschau, darunter der Export.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { tmdbRating } from './film.js';
import { mountLetterboxd } from './letterboxd.js';

const POLL = 700; // Millisekunden
const NAMES = { imdb: 'IMDb', letterboxd: 'Letterboxd' };
const count = (n, one, many) => `${n} ${n === 1 ? one : many}`;
const withYear = (t) => (t.year ? `${t.name ?? t.title} (${t.year})` : t.name ?? t.title);
const stars = (rating) => (rating ? starsText(rating) : html`<span class="meta-label">ohne Sterne</span>`);

const start = (error) => html`
  <p class="body-copy">Hast du beides, nimm zuerst IMDb, dann Letterboxd: Bei Filmen in beiden gilt Letterboxd. Serien und was du selbst eingetragen hast, bleiben unverändert.</p>
  <ul class="import-help body-copy">
    <li><strong>IMDb:</strong> „Your ratings“ öffnen, „Export“ antippen und die CSV-Datei laden.</li>
    <li><strong>Letterboxd:</strong> Im Browser unter „Settings“, „Data“ exportieren. Die ZIP-Datei nicht entpacken.</li>
  </ul>
  ${error ? html`<div class="alert-box" role="alert">${error}</div>` : ''}
  <div><input type="file" data-file hidden aria-label="Datei" accept=".zip,.csv,application/zip,text/csv"><button type="button" class="btn btn--primary" data-pick>Datei auswählen</button></div>`;

const running = ({ done, total }) => html`
  <p class="body-copy" role="status">${total ? `${done} von ${total} Titeln zugeordnet …` : 'Datei wird gelesen …'}</p>
  <div class="progress" aria-hidden="true"><span></span></div>
  <div><button type="button" class="btn" data-discard>Abbrechen</button></div>`;

const preview = (p) => {
  const facts = [
    [p.new, 'neuer Eintrag', 'neue Einträge'],
    [p.watchlist, 'Titel für die Watchlist', 'Titel für die Watchlist'],
    [p.replaced.length, 'Titel ersetzt die Angaben von IMDb', 'Titel ersetzen die Angaben von IMDb'],
    [p.present, 'schon vorhanden, bleibt', 'schon vorhanden, bleiben'],
    [p.skipped, 'ausgelassen, etwa eine einzelne Folge', 'ausgelassen, etwa einzelne Folgen'],
  ].filter(([n]) => n);
  return html`
    <p class="body-copy">Vorschau für <strong>${NAMES[p.source]}</strong>. Noch ist nichts geändert.</p>
    <ul class="list">${facts.map(([n, one, many]) => html`<li class="list-row"><span class="import-count big-number">${n}</span><span class="grow">${n === 1 ? one : many}</span></li>`)}</ul>
    ${p.unclear.length ? html`<section class="stack stack--tight"><h3 class="panel-title">Bitte bestätigen (${p.unclear.length})</h3>
      <p class="hint">Hier passt kein Film eindeutig. Ohne Auswahl wird der Titel ausgelassen.</p>
      <div class="stack">${p.unclear.map((u, i) => html`<div class="field"><label for="unclear-${i}">${withYear(u)}</label>
        <select class="select" id="unclear-${i}" data-unclear="${i}"><option value="">Auslassen</option>${u.candidates.map((c) => html`<option value="${c.tmdb_id}">${[withYear(c), tmdbRating(c)].filter(Boolean).join(' · ')}</option>`)}</select></div>`)}</div></section>` : ''}
    ${p.replaced.length ? html`<details><summary class="import-summary">Was sich ändert (${p.replaced.length})</summary><ul class="list">${p.replaced.map((r) => html`
      <li class="list-row"><span class="grow list-row-title">${r.title}</span><span class="row">${stars(r.before)}<span class="meta-label">wird</span>${stars(r.after)}</span></li>`)}</ul></details>` : ''}
    ${p.missing.length ? html`<details><summary class="import-summary">Bei TMDB nicht gefunden (${p.missing.length})</summary><ul class="list">${p.missing.map((m) => html`<li class="list-row">${withYear(m)}</li>`)}</ul></details>` : ''}
    <div class="form-actions"><button type="button" class="btn" data-discard>Verwerfen</button><button type="button" class="btn btn--primary" data-confirm>Übernehmen</button></div>`;
};

export async function importView({ root, signal, onLeave }) {
  render(root, html`
    <div class="page-head"><h1 class="section-title">Import und Export</h1></div>
    <div class="stack">
      <section class="panel stack" aria-labelledby="import-title"><h2 class="panel-title" id="import-title" tabindex="-1">Import</h2><div class="stack" data-import></div></section>
      <section class="panel stack" aria-labelledby="letterboxd-title"><h2 class="panel-title" id="letterboxd-title" tabindex="-1">Letterboxd</h2><div class="stack" data-letterboxd></div></section>
      <section class="panel stack" aria-labelledby="export-title"><h2 class="panel-title" id="export-title">Export</h2>
        <p class="body-copy">„Alles“ enthält Tagebuch, Watchlist, Serien und Notizen. Die Datei für Letterboxd lädst du dort unter „Import your data“ hoch. Sie enthält nur Filme, die dort noch nicht stehen, und keine Notizen.</p>
        <div class="row"><a class="btn" href="/api/export/movies.csv" download>Alles</a><a class="btn" href="/api/export/letterboxd.csv" download>Für Letterboxd</a></div>
      </section>
    </div>`);
  const el = $('[data-import]', root);
  let timer;
  onLeave(() => clearTimeout(timer));
  const focus = () => $('#import-title', root).focus({ preventScroll: true });
  const fail = (err) => toast(err.message, { kind: 'error' });

  const upload = async (file) => {
    render(el, running({ total: 0 }));
    $('[data-discard]', el).remove();
    try {
      await api.post('/api/import', file);
    } catch (err) {
      if (!signal.aborted) show({ status: 'failed', message: err.message });
      return;
    }
    await refresh();
  };
  const discard = async () => {
    try { await api.del('/api/import'); } catch (err) { fail(err); return; }
    clearTimeout(timer);
    show({ status: 'none' });
    focus();
  };
  const accept = async (state, btn) => {
    btn.disabled = true;
    const choices = [...el.querySelectorAll('[data-unclear]')].filter((s) => s.value)
      .map((s) => { const { name, year } = state.unclear[s.dataset.unclear]; return { name, year, tmdb_id: Number(s.value) }; });
    try {
      const done = await api.post('/api/import/confirm', { choices });
      const parts = [count(done.new, 'neuer Eintrag', 'neue Einträge'), done.replaced && `${done.replaced} ersetzt`, done.watchlist && `${done.watchlist} vorgemerkt`].filter(Boolean);
      toast(`Import fertig: ${parts.join(', ')}.`, { kind: 'ok' });
      show({ status: 'none' });
      focus();
    } catch (err) {
      btn.disabled = false;
      fail(err);
    }
  };

  function show(state) {
    if (state.status === 'running') {
      render(el, running(state));
      $('.progress span', el).style.setProperty('--value', `${(100 * state.done) / Math.max(state.total, 1)}%`);
      timer = setTimeout(() => refresh().catch((err) => { if (!signal.aborted) show({ status: 'failed', message: err.message }); }), POLL);
    } else render(el, state.status === 'ready' ? preview(state) : start(state.message));
    const input = $('[data-file]', el);
    $('[data-pick]', el)?.addEventListener('click', () => input.click());
    input?.addEventListener('change', () => { if (input.files[0]) upload(input.files[0]); });
    $('[data-discard]', el)?.addEventListener('click', discard);
    $('[data-confirm]', el)?.addEventListener('click', (e) => accept(state, e.currentTarget));
  }
  async function refresh() {
    show(await api.get('/api/import', { signal }));
  }
  await Promise.all([refresh(), mountLetterboxd($('[data-letterboxd]', root), { signal })]);
}
