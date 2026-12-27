// Vier Lieblingsfilme und vier Lieblingsserien, oben in der Statistik.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';
import { shareFavorites } from './favorites-share.js';
import { filmInfo, filmLink, poster } from './film.js';
import { mountSearch } from './search.js';

const MAX = 4;
const MAX_SUGGESTIONS = 20;
const KINDS = [
  { kind: 'film', title: 'Lieblingsfilme', one: 'Lieblingsfilm' },
  { kind: 'serie', title: 'Lieblingsserien', one: 'Lieblingsserie' },
];

const icon = (path) => html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="${path}"/></svg>`;

/** Eigene Titel, die besten zuerst. Eine Serie zählt mit ihrer besten Bewertung, auch der einer Staffel. */
function best(entries, kind, chosen) {
  const titles = new Map();
  for (const e of entries.filter((entry) => entry.kind === kind).sort((a, b) => (b.rating ?? 0) - (a.rating ?? 0))) {
    if (!titles.has(e.tmdb_id)) titles.set(e.tmdb_id, { ...e, season: null, seen: true });
  }
  return [...titles.values()].filter((e) => !chosen.some((f) => f.tmdb_id === e.tmdb_id)).slice(0, MAX_SUGGESTIONS);
}

/** Zeichnet beide Reihen in el. entries ist das Tagebuch, daraus kommen die Vorschläge. */
export function mountFavorites(el, { favorites, entries }) {
  // Gemeinsam für beide Reihen, denn „Teilen“ zeigt auf Wunsch beide.
  const chosen = Object.fromEntries(KINDS.map(({ kind }) => [kind, favorites.filter((f) => f.kind === kind)]));
  render(el, html`${KINDS.map(({ kind, title }) => html`<section class="stack stack--tight" data-favorites="${kind}" aria-label="${title}"></section>`)}`);
  for (const group of KINDS) mountRow($(`[data-favorites="${group.kind}"]`, el), { ...group, entries, chosen });
}

function mountRow(el, { kind, title, one, entries, chosen }) {
  let films = chosen[kind];
  let redrawDialog = null;

  /** Speichert die ganze Reihe. Schlägt es fehl, bleibt alles, wie es war. */
  const save = async (next) => {
    try {
      await api.put(`/api/favorites/${kind}`, { tmdb_ids: next.map((f) => f.tmdb_id) });
    } catch (err) {
      toast(err.message, { kind: 'error' });
      return false;
    }
    films = next;
    chosen[kind] = next;
    draw();
    redrawDialog?.();
    return true;
  };

  const add = async () => {
    const modal = openModal({ title: `${one} auswählen`, body: html`<div class="stack search-dialog"></div>` });
    let busy = false;
    const stop = mountSearch($('.search-dialog', modal.el), {
      kind,
      suggestions: best(entries, kind, films),
      hint: 'Deine besten',
      onPick: async (film) => {
        if (busy) return;
        if (films.some((f) => f.tmdb_id === film.tmdb_id)) { toast(`„${film.title}“ ist schon dabei.`); return; }
        busy = true;
        const slot = films.length;
        if (await save([...films, film])) {
          modal.close();
          $(`[data-slot="${slot}"]`, el)?.focus();
        }
        busy = false;
      },
    });
    $('[data-query]', modal.el).focus();
    await modal.done;
    stop();
  };

  const edit = async () => {
    const modal = openModal({ title, size: 'small', body: html`<div data-edit></div>` });
    const list = $('[data-edit]', modal.el);
    const run = async (next, focus) => {
      for (const b of list.querySelectorAll('button')) b.disabled = true;
      if (!await save(next)) redrawDialog();
      ($(focus, list) ?? $('[data-close]', modal.el)).focus();
    };
    redrawDialog = () => {
      render(list, films.length ? html`<ul class="list">${films.map((f, i) => html`
        <li class="list-row">${poster(f)}
          <span class="grow film-main"><span class="list-row-title">${f.title}</span><span class="meta-label">${filmInfo(f)}</span></span>
          ${i ? html`<button type="button" class="icon-btn" data-up="${i}" aria-label="${f.title} nach vorn" title="Nach vorn">${icon('M12 20V5M5 12l7-7 7 7')}</button>` : ''}
          <button type="button" class="icon-btn" data-remove="${i}" aria-label="${f.title} entfernen" title="Entfernen">${icon('M5 5l14 14M19 5L5 19')}</button></li>`)}</ul>`
        : html`<p class="body-copy">Alle Plätze sind frei.</p>`);
      for (const btn of list.querySelectorAll('[data-up]')) {
        const i = Number(btn.dataset.up);
        btn.addEventListener('click', () => run([...films.slice(0, i - 1), films[i], films[i - 1], ...films.slice(i + 1)], i > 1 ? `[data-up="${i - 1}"]` : '[data-remove="0"]'));
      }
      for (const btn of list.querySelectorAll('[data-remove]')) {
        const i = Number(btn.dataset.remove);
        btn.addEventListener('click', async () => {
          const before = films;
          await run(films.toSpliced(i, 1), `[data-remove="${Math.min(i, films.length - 2)}"]`);
          if (films !== before) toast(`„${before[i].title}“ entfernt.`, { actionLabel: 'Rückgängig', onAction: () => save(before) });
        });
      }
    };
    redrawDialog();
    await modal.done;
    redrawDialog = null;
    ($('[data-change]', el) ?? $('button', el))?.focus();
  };

  function draw() {
    render(el, html`
      <div class="favorites-head"><h2 class="shelf-title">${title}</h2>${films.length ? html`<div class="favorites-actions"><button type="button" class="icon-btn" data-share aria-label="${title} teilen" title="Teilen">${icon('M12 15V4M7 8l5-5 5 5M5 13v7h14v-7')}</button>
        <button type="button" class="icon-btn" data-change aria-label="${title} ändern" title="Ändern">${icon('M4 20l1-5L16 4l4 4L9 19zM13 7l4 4')}</button></div>` : ''}</div>
      <ul class="favorites">${Array.from({ length: MAX }, (_, i) => films[i]).map((f, i) => html`<li>${f
        ? html`<a href="${filmLink(f)}" data-slot="${i}"><span class="visually-hidden">${f.title}</span>${poster(f, 'w342', f.title)}</a>`
        : html`<button type="button" class="favorite-empty" data-add aria-label="${one} auswählen, Platz ${i + 1}" title="${one} auswählen">${icon('M12 5v14M5 12h14')}</button>`}</li>`)}</ul>`);
    $('[data-change]', el)?.addEventListener('click', edit);
    $('[data-share]', el)?.addEventListener('click', () => shareFavorites(chosen, kind));
    for (const btn of el.querySelectorAll('[data-add]')) btn.addEventListener('click', add);
  }
  draw();
}
