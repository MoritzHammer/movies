// Schnellmenü: langes Drücken oder Rechtsklick auf ein Plakat. Eine Abkürzung, alles darin gibt es auch auf der Seite des Titels.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';
import { filmInfo, filmLink, poster } from './film.js';
import { openShare } from './share.js';
import { latest, mountStatus } from './status.js';

const HOLD = 500;
const WOBBLE = 10; // So viele Pixel darf der Finger wandern, sonst ist es Scrollen.
const COVER = '.poster[data-quick]';

/** Das Plakat unter dem Finger. Die ganze Zeile zählt, wenn sie ein Link oder Knopf ist, ebenso die Karte zum Wischen und die Fläche mit Sternen, die unter der Maus über einem Plakat liegt. */
const coverAt = (target) => target.closest?.(COVER) ?? target.closest?.('a, button')?.querySelector(COVER) ?? target.closest?.('.wall > li, .swipe-card')?.querySelector(COVER);

const shownDialog = () => document.querySelector('.modal-backdrop');

/** Die Ansicht wird erst neu gezeichnet, wenn kein Dialog mehr darüber offen ist. Er arbeitet sonst mit einer Seite weiter, die es nicht mehr gibt. */
const dialogsClosed = () => new Promise((resolve) => {
  if (!shownDialog()) { resolve(); return; }
  const watch = new MutationObserver(() => { if (!shownDialog()) { watch.disconnect(); resolve(); } });
  watch.observe(document.body, { childList: true });
});

/** onChanged kommt, sobald das Menü nach einer Änderung zu ist, und nach „Rückgängig“. */
async function openQuick(path, onChanged) {
  const load = () => api.get(`/api/titles/${path}`);
  let film;
  try {
    film = await load();
  } catch (err) {
    toast(err.message, { kind: 'error' });
    return;
  }
  const modal = openModal({
    title: film.title, size: 'small',
    body: html`<div class="film-head">${poster(film, 'w342', { quick: false })}<p class="meta-label grow">${filmInfo(film)}</p></div>
      <div class="title-status" data-state></div><div class="form-actions" data-actions></div>`,
  });
  const actions = $('[data-actions]', modal.el);
  const drawActions = () => {
    const shared = latest(film.viewings) ?? film.viewings[0];
    render(actions, html`${shared ? html`<button type="button" class="btn" data-share>Teilen</button>` : ''}${location.hash === filmLink(film) ? '' : html`<a class="btn" href="${filmLink(film)}">Zur Seite</a>`}`);
    $('[data-share]', actions)?.addEventListener('click', () => openShare({ ...film, ...shared }));
    $('a', actions)?.addEventListener('click', () => {
      changed = false;
      modal.close();
      for (let el = shownDialog(); el; el = shownDialog()) el.querySelector('[data-close]').click(); // etwa die Suche darunter
    });
  };
  let changed = false;
  mountStatus($('[data-state]', modal.el), {
    film,
    rest: 'offen',
    refresh: async () => {
      if (!modal.el.isConnected) { await onChanged(); return null; }
      changed = true;
      film = await load();
      drawActions();
      return film;
    },
  });
  drawActions();
  await modal.done;
  if (changed) await onChanged();
}

/** reload zeichnet die Ansicht neu. Danach steht die Seite wieder an derselben Stelle. */
export function initQuickMenu(reload) {
  let timer;
  let start;
  let opening = false;

  const open = async (path) => {
    if (opening) return;
    opening = true;
    const again = () => document.querySelector(`#main :is(a, button):has([data-quick="${path}"])`)?.focus({ preventScroll: true });
    const { hash } = location;
    try {
      await openQuick(path, async () => {
        await dialogsClosed();
        if (location.hash !== hash) return;
        const y = scrollY;
        await reload();
        scrollTo(0, y);
        again();
      });
    } finally {
      opening = false;
    }
  };
  const cancel = () => { clearTimeout(timer); timer = null; };

  document.addEventListener('pointerdown', (e) => {
    cancel();
    start = null;
    const cover = e.pointerType !== 'mouse' && e.isPrimary && coverAt(e.target);
    if (!cover) return;
    start = e;
    timer = setTimeout(() => {
      timer = null;
      // Das Loslassen soll weder den Titel öffnen noch das Menü gleich wieder schließen.
      const swallow = (click) => { click.preventDefault(); click.stopPropagation(); };
      document.addEventListener('click', swallow, { capture: true });
      const release = () => setTimeout(() => document.removeEventListener('click', swallow, { capture: true }), 100);
      for (const type of ['pointerup', 'pointercancel']) document.addEventListener(type, release, { capture: true, once: true });
      open(cover.dataset.quick);
    }, HOLD);
  });
  document.addEventListener('pointermove', (e) => { if (timer && Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) > WOBBLE) cancel(); });
  for (const type of ['pointerup', 'pointercancel']) document.addEventListener(type, cancel);
  document.addEventListener('scroll', cancel, { capture: true, passive: true });

  // Mit dem Finger begänne sonst nach langem Drücken das Ziehen, etwa in der Tierlist. Mit der Maus geht es weiter.
  document.addEventListener('dragstart', (e) => { if (start) { e.preventDefault(); e.stopPropagation(); } }, { capture: true });

  // Rechtsklick und die Menütaste. Android meldet so auch das lange Drücken, dort öffnet schon der Zeitgeber.
  document.addEventListener('contextmenu', (e) => {
    const cover = coverAt(e.target);
    if (!cover || e.shiftKey) return;
    e.preventDefault();
    if (e.pointerType !== 'touch') open(cover.dataset.quick);
  });
}
