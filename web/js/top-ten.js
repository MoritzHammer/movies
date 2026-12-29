// Top 10 des Jahres: die besten Filme und Serien selbst wählen, aus dem, was in dem Jahr im Tagebuch steht.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { starsText } from '/kit/js/stars.js';
import { openModal, toast } from '/kit/js/ui.js';
import { filmLink, poster } from './film.js';
import { count, yearsOf } from './rated.js';
import { shareTopTen } from './top-ten-share.js';

const MAX = 10;
const KINDS = [['film', 'Filme'], ['serie', 'Serien']];

const icon = (path) => html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="${path}"/></svg>`;

/** Alles aus einem Jahr einmal, die besten zuerst. Eine Serie zählt mit ihrer besten Bewertung, auch der einer Staffel. */
function seen(entries, year, kind) {
  const titles = new Map();
  for (const e of entries.filter((entry) => entry.kind === kind && entry.watched_on.startsWith(year)).sort((a, b) => (b.rating ?? 0) - (a.rating ?? 0))) {
    if (!titles.has(e.tmdb_id)) titles.set(e.tmdb_id, { ...e, season: null });
  }
  return titles;
}

export async function topTenView({ root, query, signal }) {
  const [all, places] = await Promise.all(['/api/diary', '/api/top-ten'].map((path) => api.get(path, { signal })));
  const years = yearsOf(all);
  if (!years.length) {
    render(root, html`<div class="page-head"><h1 class="section-title">Top 10</h1></div>
      <div class="state-box"><h2 class="panel-title">Noch nichts zu wählen</h2><p class="body-copy">Sobald etwas im Tagebuch steht, wählst du hier deine Top 10 des Jahres.</p></div>`);
    return;
  }
  const now = `${new Date().getFullYear()}`;
  let year = [query.get('jahr'), now].find((y) => years.includes(y)) ?? years[0];
  let kind = query.get('art') === 'serie' ? 'serie' : 'film';
  render(root, html`
    <div class="page-head"><h1 class="section-title">Top 10</h1>
      <select class="select sort-select" data-year aria-label="Jahr">${years.map((y) => html`<option value="${y}" ${y === year ? 'selected' : ''}>${y}</option>`)}</select></div>
    <div class="stack stack--loose">
      <div class="seg-group" role="group" aria-label="Filme oder Serien">${KINDS.map(([key, label]) => html`<button type="button" data-kind="${key}">${label}</button>`)}</div>
      <div class="stack stack--loose" data-choice></div>
    </div>`);

  // Je Jahr und Art eine Liste. Gezeigt wird sofort, gespeichert der Reihe nach.
  const lists = new Map();
  const listOf = (y, k) => {
    const key = `${y}/${k}`;
    if (!lists.has(key)) {
      const titles = seen(all, y, k);
      const films = places.filter((p) => `${p.year}` === y && p.kind === k).map((p) => titles.get(p.tmdb_id)).filter(Boolean);
      lists.set(key, { key, titles, films, saved: films, queue: Promise.resolve() });
    }
    return lists.get(key);
  };
  const current = () => listOf(year, kind);
  let redrawDialog = null;

  const show = (list) => { if (list === current()) draw(); redrawDialog?.(); };
  const save = (list, next) => {
    list.films = next;
    show(list);
    list.queue = list.queue.then(async () => {
      try {
        await api.put(`/api/top-ten/${list.key}`, { tmdb_ids: next.map((f) => f.tmdb_id) });
        list.saved = next;
      } catch (err) {
        toast(err.message, { kind: 'error' });
        // Wartet schon eine neuere Auswahl, entscheidet die.
        if (list.films === next) { list.films = list.saved; show(list); }
      }
    });
  };

  const edit = async () => {
    const list = current();
    const modal = openModal({ title: `Top 10 ${KINDS.find(([key]) => key === kind)[1]} ${year}`, size: 'small', body: html`<div data-edit></div>` });
    const el = $('[data-edit]', modal.el);
    redrawDialog = () => {
      const { films } = list;
      render(el, films.length ? html`<ul class="list">${films.map((f, i) => html`
        <li class="list-row">
          <select class="select place-select" data-place="${i}" aria-label="Platz von ${f.title}">${films.map((_, n) => html`<option value="${n}" ${n === i ? 'selected' : ''}>${n + 1}</option>`)}</select>
          ${poster(f)}
          <span class="grow film-main"><span class="list-row-title">${f.title}</span>${starsText(f.rating)}</span>
          <button type="button" class="icon-btn" data-remove="${i}" aria-label="${f.title} entfernen" title="Entfernen">${icon('M5 5l14 14M19 5L5 19')}</button></li>`)}</ul>`
        : html`<p class="body-copy">Alle Plätze sind frei.</p>`);
    };
    const focus = (selector) => ($(selector, el) ?? $('[data-close]', modal.el)).focus();
    el.addEventListener('change', (e) => {
      const from = Number(e.target.dataset.place);
      const to = Number(e.target.value);
      save(list, list.films.toSpliced(from, 1).toSpliced(to, 0, list.films[from]));
      focus(`[data-place="${to}"]`);
    });
    el.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-remove]');
      if (!btn) return;
      const i = Number(btn.dataset.remove);
      const before = list.films;
      save(list, before.toSpliced(i, 1));
      focus(`[data-remove="${Math.min(i, before.length - 2)}"]`);
      toast(`„${before[i].title}“ entfernt.`, { actionLabel: 'Rückgängig', onAction: () => { save(list, before); if (redrawDialog) focus(`[data-remove="${i}"]`); } });
    });
    redrawDialog();
    await modal.done;
    redrawDialog = null;
    ($('[data-change]', root) ?? $(`[data-kind="${kind}"]`, root))?.focus();
  };

  function draw() {
    const list = current();
    const { films, titles } = list;
    const label = KINDS.find(([key]) => key === kind)[1];
    const rest = [...titles.values()].filter((t) => !films.some((f) => f.tmdb_id === t.tmdb_id));
    for (const btn of root.querySelectorAll('[data-kind]')) btn.setAttribute('aria-pressed', String(btn.dataset.kind === kind));
    const el = $('[data-choice]', root);
    render(el, html`
      <section class="stack stack--tight" aria-label="Deine Top 10">
        <div class="favorites-head"><h2 class="shelf-title">Meine Top 10 ${label} ${year}</h2>${films.length ? html`<div class="favorites-actions"><button type="button" class="icon-btn" data-share aria-label="Top 10 teilen" title="Teilen">${icon('M12 15V4M7 8l5-5 5 5M5 13v7h14v-7')}</button>
          <button type="button" class="icon-btn" data-change aria-label="Top 10 ändern" title="Reihenfolge ändern oder entfernen">${icon('M4 20l1-5L16 4l4 4L9 19zM13 7l4 4')}</button></div>` : ''}</div>
        <ol class="top-ten wall">${Array.from({ length: MAX }, (_, i) => films[i]).map((f, i) => html`<li>${f
          ? html`<a href="${filmLink(f)}"><span class="visually-hidden">Platz ${i + 1}: ${f.title}</span>${poster(f, 'w342')}<span class="rank" aria-hidden="true">${i + 1}</span></a>`
          : html`<span class="top-ten-empty"><span class="visually-hidden">Platz ${i + 1} ist frei</span><span aria-hidden="true">${i + 1}</span></span>`}</li>`)}</ol>
      </section>
      <section class="stack stack--tight" aria-label="Zur Auswahl">
        <h2 class="shelf-title">Gesehen in ${year}</h2>
        ${rest.length ? html`<p class="meta-label">${films.length < MAX ? `Tippe an, was auf Platz ${films.length + 1} soll.` : 'Alle zehn Plätze sind vergeben.'}</p>
          <ul class="wall">${rest.map((t) => html`<li><button type="button" class="top-ten-add" data-add="${t.tmdb_id}" aria-label="${t.title} auf Platz ${Math.min(films.length + 1, MAX)}" ${films.length < MAX ? '' : 'disabled'}>
            ${poster(t, 'w342', t.title)}${t.rating ? html`<span class="badge">${starsText(t.rating)}</span>` : ''}</button></li>`)}</ul>`
          : html`<p class="body-copy">${titles.size ? `Alles Gesehene ist dabei, ${count(titles.size, 'Titel', 'Titel')}.` : `${year} stehen keine ${label} im Tagebuch.`}</p>`}
      </section>`);
    $('[data-change]', el)?.addEventListener('click', edit);
    $('[data-share]', el)?.addEventListener('click', () => shareTopTen(films, kind, year));
    const buttons = [...el.querySelectorAll('[data-add]')];
    buttons.forEach((btn, i) => btn.addEventListener('click', () => {
      const film = titles.get(Number(btn.dataset.add));
      const before = list.films;
      save(list, [...before, film]);
      const next = el.querySelectorAll('[data-add]:not(:disabled)');
      (next[Math.min(i, next.length - 1)] ?? $('[data-change]', el)).focus({ preventScroll: true });
      toast(`„${film.title}“ steht auf Platz ${before.length + 1}.`, { kind: 'ok', actionLabel: 'Rückgängig', onAction: () => save(list, list.films.filter((f) => f !== film)) });
    }));
  }

  const apply = () => { history.replaceState(null, '', `#/top?${new URLSearchParams({ jahr: year, art: kind })}`); draw(); };
  $('[data-year]', root).addEventListener('change', (e) => { year = e.target.value; apply(); });
  for (const btn of root.querySelectorAll('[data-kind]')) btn.addEventListener('click', () => { kind = btn.dataset.kind; apply(); });
  draw();
}
