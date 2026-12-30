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
  <p class="body-copy">Du kannst mehrere Dateien auf einmal auswählen, auch von beiden Diensten. Bei Titeln in beiden gilt Letterboxd. Was du selbst eingetragen hast, bleibt unverändert.</p>
  <details class="fold"><summary class="fold-head">So bekommst du die Dateien</summary><ul class="import-help body-copy">
    <li><strong>Letterboxd:</strong> Im Browser unter „Settings“, „Data“ exportieren. Es geht das ZIP oder jede CSV daraus: „diary“, „ratings“, „watched“, „watchlist“ und „reviews“. Kritiken werden zur Notiz.</li>
    <li><strong>IMDb:</strong> „Your ratings“ und „Your watchlist“ öffnen, jeweils „Export“ antippen und die CSV laden.</li>
  </ul></details>
  ${error ? html`<div class="alert-box" role="alert">${error}</div>` : ''}
  <div><input type="file" data-file hidden multiple aria-label="Dateien" accept=".zip,.csv,application/zip,text/csv"><button type="button" class="btn btn--primary" data-pick>Dateien auswählen</button></div>`;

const running = ({ done = 0, total }) => html`
  <p class="body-copy" role="status">${total ? `${done} von ${total} Titeln zugeordnet …` : 'Dateien werden gelesen …'}</p>
  <div class="progress" aria-hidden="true"><span data-vars="--value:${(100 * done) / Math.max(total, 1)}%"></span></div>
  <div><button type="button" class="btn" data-discard>Abbrechen</button></div>`;

const preview = (p) => {
  const facts = [
    [p.new, 'neuer Eintrag', 'neue Einträge'],
    [p.watchlist, 'Titel für die Watchlist', 'Titel für die Watchlist'],
    [p.seen, 'Titel geht von der Watchlist, weil schon gesehen', 'Titel gehen von der Watchlist, weil schon gesehen'],
    [p.replaced.length, 'Titel bekommt die Angaben von Letterboxd', 'Titel bekommen die Angaben von Letterboxd'],
    [p.filled, 'Eintrag bekommt fehlende Sterne oder Notiz', 'Einträge bekommen fehlende Sterne oder Notiz'],
    [p.notes, 'Kritik wird zur Notiz', 'Kritiken werden zur Notiz'],
    [p.present, 'schon vorhanden, bleibt', 'schon vorhanden, bleiben'],
    [p.removed, 'hast du gelöscht, bleibt weg', 'hast du gelöscht, bleiben weg'],
    [p.skipped, 'ausgelassen, etwa eine einzelne Folge', 'ausgelassen, etwa einzelne Folgen'],
  ].filter(([n]) => n);
  return html`
    <p class="body-copy">Vorschau für <strong>${p.sources.map((s) => NAMES[s]).join(' und ')}</strong>. Noch ist nichts geändert.</p>
    <ul class="list">${facts.map(([n, one, many]) => html`<li class="list-row"><span class="import-count big-number">${n}</span><span class="grow">${n === 1 ? one : many}</span></li>`)}</ul>
    ${p.ignored.length ? html`<p class="hint">Dafür gibt es in Movies keinen Platz: ${p.ignored.join(', ')}.</p>` : ''}
    ${p.unclear.length ? html`<section class="stack stack--tight"><h3 class="panel-title">Bitte bestätigen (${p.unclear.length})</h3>
      <p class="hint">Hier passt kein Titel eindeutig. Ohne Auswahl wird der Titel ausgelassen.</p>
      <div class="stack">${p.unclear.map((u, i) => html`<div class="field"><label for="unclear-${i}">${withYear(u)}</label>
        <select class="select" id="unclear-${i}" data-unclear="${i}"><option value="">Auslassen</option>${u.candidates.map((c) => html`<option value="${c.kind}/${c.tmdb_id}">${[withYear(c), c.kind === 'serie' ? 'Serie' : 'Film', tmdbRating(c)].filter(Boolean).join(' · ')}</option>`)}</select></div>`)}</div></section>` : ''}
    ${p.replaced.length ? html`<details><summary class="import-summary">Was sich ändert (${p.replaced.length})</summary><ul class="list">${p.replaced.map((r) => html`
      <li class="list-row"><span class="grow list-row-title">${r.title}</span><span class="row">${stars(r.before)}<span class="meta-label">wird</span>${stars(r.after)}</span></li>`)}</ul></details>` : ''}
    ${p.missing.length ? html`<details><summary class="import-summary">Bei TMDB nicht gefunden (${p.missing.length})</summary><ul class="list">${p.missing.map((m) => html`<li class="list-row">${withYear(m)}</li>`)}</ul></details>` : ''}
    <div class="form-actions"><button type="button" class="btn" data-discard>Verwerfen</button><button type="button" class="btn btn--primary" data-confirm>Übernehmen</button></div>`;
};

export async function importView({ root, signal, onLeave }) {
  render(root, html`
    <div class="page-head"><h1 class="section-title">Import und Export</h1></div>
    <div class="stack narrow">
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

  const upload = async (files) => {
    render(el, running({ total: 0 }));
    $('[data-discard]', el).remove();
    try {
      // Alle Dateien in einem Stück, dazu Name und Größe einer jeden.
      const list = files.map(({ name, size }) => ({ name, size }));
      await api.post(`/api/import?files=${encodeURIComponent(JSON.stringify(list))}`, new Blob(files));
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
      .map((s) => { const { name, year } = state.unclear[s.dataset.unclear]; const [kind, id] = s.value.split('/'); return { name, year, kind, tmdb_id: Number(id) }; });
    try {
      const done = await api.post('/api/import/confirm', { choices });
      const parts = [count(done.new, 'neuer Eintrag', 'neue Einträge'), done.replaced && `${done.replaced} ersetzt`, done.filled && `${done.filled} ergänzt`, done.watchlist && `${done.watchlist} vorgemerkt`].filter(Boolean);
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
      timer = setTimeout(() => refresh().catch((err) => { if (!signal.aborted) show({ status: 'failed', message: err.message }); }), POLL);
    } else render(el, state.status === 'ready' ? preview(state) : start(state.message));
    const input = $('[data-file]', el);
    $('[data-pick]', el)?.addEventListener('click', () => input.click());
    input?.addEventListener('change', () => { if (input.files.length) upload([...input.files]); });
    $('[data-discard]', el)?.addEventListener('click', discard);
    $('[data-confirm]', el)?.addEventListener('click', (e) => accept(state, e.currentTarget));
  }
  async function refresh() {
    show(await api.get('/api/import', { signal }));
  }
  await Promise.all([refresh(), mountLetterboxd($('[data-letterboxd]', root), { signal })]);
}
