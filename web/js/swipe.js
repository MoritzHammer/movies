// Eine Karte nach rechts oder links wischen: beim Filmsucher, auch für den Gast, und beim Nachtragen. Deshalb nur mit Dateien aus dem Kit.
import { html } from '/kit/js/dom.js';

const FAR = 80; // So viele Pixel zählt ein Wischen.

export const cross = html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" aria-hidden="true"><path d="M5 5l14 14M19 5L5 19"/></svg>`;
export const check = html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" aria-hidden="true"><path d="M4 13l5 5L20 6"/></svg>`;
export const undo = html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M9 7L4 12l5 5M4 12h10a5 5 0 0 1 0 10h-2"/></svg>`;

/**
 * Wischen und Pfeiltasten sind die Abkürzung zu den Knöpfen mit data-vote="yes" und "no" in root. Senkrecht bleibt Scrollen (touch-action im CSS).
 * decide(true) heißt rechts, busy() sperrt, solange schon entschieden ist.
 */
export function bindSwipe(root, { card, decide, busy }) {
  root.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowRight') decide(true);
    else if (e.key === 'ArrowLeft') decide(false);
    else return;
    e.preventDefault();
  });
  let from = null;
  let moved = 0;
  const lean = (x) => {
    moved = x;
    card.style.setProperty('--x', `${x}px`);
    card.style.setProperty('--turn', `${x / 24}deg`);
    for (const btn of root.querySelectorAll('[data-vote]')) btn.classList.toggle('is-near', Math.abs(x) >= FAR && (x > 0) === (btn.dataset.vote === 'yes'));
  };
  card.addEventListener('pointerdown', (e) => { if (e.isPrimary && e.button === 0) { from = e.clientX; moved = 0; } });
  card.addEventListener('pointermove', (e) => {
    if (from === null || busy()) return;
    const x = e.clientX - from;
    if (!moved && Math.abs(x) < 10) return;
    if (!moved) { card.setPointerCapture(e.pointerId); card.classList.add('is-moving'); }
    lean(x);
  });
  const release = (done) => {
    if (from === null) return;
    from = null;
    card.classList.remove('is-moving');
    if (done && Math.abs(moved) >= FAR) decide(moved > 0);
    else lean(0);
  };
  card.addEventListener('pointerup', () => release(true));
  card.addEventListener('pointercancel', () => release(false));
  // Nach dem Wischen soll der Titel darunter nicht aufgehen.
  card.addEventListener('click', (e) => { if (busy()) e.preventDefault(); }, true);
}
