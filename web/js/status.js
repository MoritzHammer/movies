// Sterne und Status eines Titels: auf seiner Seite und beim Zeigen auf ein Plakat.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { mountStars } from '/kit/js/stars.js';
import { toast } from '/kit/js/ui.js';
import { addToWatchlist, logViewing, openViewing, setStarted, setState, today } from './film.js';
import { priorityField, savePriority } from './priority.js';
import { openPosition, positionText } from './position.js';
import { planField, savePlan } from './plan.js';
import { bindOffers, offerRow } from './together.js';

const icon = (path) => html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="${path}"/></svg>`;
export const ICONS = { watchlist: icon('M6 4h12v16l-6-5-6 5z'), laeuft: icon('M7 4l12 8-12 8z'), gesehen: icon('M4 12l6 6L20 6') };

/** Neuester Eintrag mit Sternen, sonst der neueste überhaupt. season null heißt Film oder ganze Serie. */
export const latest = (viewings, season = null) => {
  const own = viewings.filter((v) => v.season === season);
  return own.find((v) => v.rating) ?? own[0];
};

/** Was gerade gilt. Wieder Vorgemerktes zählt als vorgemerkt, auch wenn es schon gesehen ist. */
export const statusOf = (film) => (film.watchlist_id ? film.state ?? (film.started ? 'laeuft' : 'watchlist') : film.viewings.length ? 'gesehen' : '');

/** Die Staffel, in der man gerade ist: laut Stand, sonst die nach der letzten gesehenen. Nur bei angefangenen Serien. */
export const nextSeason = (film) => {
  if (!film.started || film.kind !== 'serie') return null;
  if (film.at_season) return film.at_season;
  const next = Math.max(0, ...film.viewings.map((v) => v.season ?? 0)) + 1;
  return film.seasons && next > film.seasons ? null : next;
};

export const saveEntry = (entry, change) => {
  const { watched_on, rating, note, season } = { ...entry, ...change };
  return api.put(`/api/diary/${entry.id}`, { watched_on, rating, note, season });
};

/** Sterne gehören zur neuesten Sichtung. Ohne Sichtung entsteht eine von heute. */
async function rate(film, value, onChanged) {
  const newest = film.viewings.find((v) => v.season === null);
  const entry = value === null ? latest(film.viewings) : newest;
  if (entry) {
    await saveEntry(entry, { rating: value });
    entry.rating = value;
  } else if (value) {
    const body = { watched_on: today(), rating: value, note: null, season: null };
    const { id } = await logViewing(film, body, onChanged);
    film.viewings.unshift({ ...body, id });
  }
}

/**
 * film braucht viewings, watchlist_id und started. refresh() holt nach jeder Änderung den neuen Stand:
 * Es gibt den Titel zurück oder nichts, wenn die Ansicht sich selbst neu zeichnet.
 * rest zeigt zusätzlich „Planen“ mit Priorität, Jahr und Stand, mit 'offen' gleich aufgeklappt.
 * Darüber steht, was andere mit einem geschaut haben (together.js).
 * Bei Angefangenem stehen Stand, „Pausiert“ und „Abgebrochen“ sichtbar darüber.
 */
export function mountStatus(el, { film, refresh, rest = false }) {
  let current = film;
  let queue = Promise.resolve();
  let last = 0;
  let planOpen = rest === 'offen';

  // Der Reihe nach, damit schnelles Tippen nicht zwei Einträge anlegt. Neu gezeichnet wird erst nach dem letzten Tipp.
  const change = (work) => {
    const mine = ++last;
    queue = queue.then(async () => {
      try { await work(); } catch (err) { toast(err.message, { kind: 'error' }); }
      if (mine === last) await update();
    });
  };
  const update = async () => {
    const next = await refresh();
    if (!next || !el.isConnected) return;
    const focused = el.contains(document.activeElement) && document.activeElement.dataset;
    current = next;
    draw();
    if (focused?.star) $(`[data-star="${focused.star}"]`, el)?.focus({ preventScroll: true });
    if (focused?.priority) $('[data-priority]', el)?.focus({ preventScroll: true });
    if (focused?.plan) $(`[data-plan="${focused.plan}"]`, el)?.focus({ preventScroll: true });
    if (focused?.status) $(`[data-status="${focused.status}"]`, el)?.focus({ preventScroll: true });
  };

  const choose = {
    watchlist: () => change(async () => {
      const { watchlist_id: id, started } = current;
      if (!id) await addToWatchlist(current);
      else if (started) await setStarted(current, false);
      else {
        await api.del(`/api/watchlist/${id}`);
        toast('Von der Watchlist genommen.', { actionLabel: 'Rückgängig', onAction: async () => { await api.post(`/api/watchlist/${id}/restore`); await update(); } });
      }
    }),
    laeuft: () => change(() => setStarted(current, statusOf(current) !== 'laeuft')),
    pausiert: () => change(() => setState(current, current.state === 'pausiert' ? null : 'pausiert')),
    abgebrochen: () => change(() => setState(current, current.state === 'abgebrochen' ? null : 'abgebrochen')),
    stand: () => openPosition({ film: current, season: nextSeason(current), onChanged: update }),
    gesehen: () => openViewing({ film: { ...current, id: null, rating: null, note: null, season: nextSeason(current) }, onChanged: update }),
  };

  function draw() {
    const status = statusOf(current);
    const button = (key, label) => html`<button type="button" data-status="${key}" aria-pressed="${status === key}" title="${label}">${ICONS[key]}<span>${label}</span></button>`;
    const running = ['laeuft', 'pausiert', 'abgebrochen'].includes(status);
    const stand = html`<div><button type="button" class="btn" data-status="stand">${positionText(current) ? `Stand: ${positionText(current)}` : 'Stand merken'}</button></div>`;
    const plans = [!running && current.priority && `Priorität ${current.priority}`, ...(current.list_years ?? [])].filter(Boolean);
    const offers = rest ? current.together ?? [] : [];
    render(el, html`${offers.length ? html`<ul class="list together" aria-label="Zusammen geschaut">${offers.map((o, i) => offerRow(o, i, true))}</ul>` : ''}<div data-stars></div>
      <div class="states" role="group" aria-label="Status">${button('watchlist', 'Watchlist')}${button('laeuft', 'Schaue ich')}${button('gesehen', 'Gesehen')}</div>
      ${rest && running ? stand : ''}
      ${rest && current.kind === 'serie' && running ? html`<div class="row" role="group" aria-label="Schaust du nicht weiter?">${[['pausiert', 'Pausiert'], ['abgebrochen', 'Abgebrochen']].map(([key, label]) => html`<button type="button" class="btn" data-status="${key}" aria-pressed="${status === key}">${label}</button>`)}</div>` : ''}
      ${rest ? html`<details class="fold plan-fold" ${planOpen ? 'open' : ''}><summary class="fold-head"><span>Planen</span><span class="meta-label grow">${plans.join(', ')}</span></summary>
        <div class="fold-body stack">${priorityField(current, status)}${planField(current)}${running ? '' : stand}</div></details>` : ''}`);
    bindOffers(el, offers, update);
    $('details', el)?.addEventListener('toggle', (e) => { planOpen = e.target.open; });
    mountStars($('[data-stars]', el), { value: latest(current.viewings)?.rating ?? null, onChange: (value) => change(() => rate(current, value, update)) });
    $('[data-priority]', el)?.addEventListener('change', (e) => { const value = Number(e.target.value) || null; change(() => savePriority(current, value)); });
    for (const btn of el.querySelectorAll('[data-plan]')) btn.addEventListener('click', () => change(() => savePlan(current, Number(btn.dataset.plan))));
    for (const btn of el.querySelectorAll('[data-status]')) btn.addEventListener('click', () => choose[btn.dataset.status]());
  }
  draw();
}
