// Jahresfilter: eine Leiste mit zwei Griffen, darunter dieselben Jahre zum Eintippen.
// Zugeklappt, weil „Entdecken“ am Tablet sonst über 25 Bedienelemente im ersten Blick käme. Offen, sobald Jahre gewählt sind.
import { $, html, render } from '/kit/js/dom.js';

/**
 * picked ist { von, bis }. null heißt: auf dieser Seite offen, der Griff steht dann ganz am Rand.
 * onChange kommt erst beim Loslassen oder nach dem Eintippen.
 */
export function mountYears(el, { oldest, picked, onChange }) {
  const newest = new Date().getFullYear();
  render(el, html`
    <details class="fold" ${picked.von || picked.bis ? 'open' : ''}><summary class="fold-head"><span>Jahre</span><span class="meta-label grow" data-value></span></summary><div class="fold-body">
    <div class="years-track"><input type="range" data-a aria-label="Von Jahr" min="${oldest}" max="${newest}"><input type="range" data-b aria-label="Bis Jahr" min="${oldest}" max="${newest}"></div>
    <div class="years-fields"><label>Von <input class="input" type="number" inputmode="numeric" data-from min="${oldest}" max="${newest}"></label>
      <button type="button" class="btn btn--quiet" data-reset>Alle Jahre</button>
      <label>Bis <input class="input" type="number" inputmode="numeric" data-to min="${oldest}" max="${newest}"></label></div></div></details>`);
  const [a, b, from, to, reset] = ['[data-a]', '[data-b]', '[data-from]', '[data-to]', '[data-reset]'].map((s) => $(s, el));
  const track = $('.years-track', el);
  const limits = ([low, high]) => ({ von: low === oldest ? null : low, bis: high === newest ? null : high });
  // Die Griffe dürfen aneinander vorbei, das kleinere Jahr ist immer „Von“. So klemmt nichts, wenn beide auf demselben Jahr stehen.
  const sorted = (x, y) => [Number(x), Number(y)].sort((m, n) => m - n);

  const paint = ([low, high]) => {
    const part = (year) => (year - oldest) / (newest - oldest);
    track.style.setProperty('--from', part(low));
    track.style.setProperty('--to', part(high));
    [from.value, to.value] = [low, high];
    $('[data-value]', el).textContent = yearsText(limits([low, high])) || 'alle';
    reset.hidden = low === oldest && high === newest;
  };
  const place = (years) => { [a.value, b.value] = years; paint(years); };
  const pick = (years) => {
    place(years);
    const next = limits(years);
    if (next.von === picked.von && next.bis === picked.bis) return;
    picked = next;
    onChange(next);
  };
  const typed = (field, open) => (field.value === '' ? open : Math.min(newest, Math.max(oldest, Math.round(Number(field.value)))));

  for (const handle of [a, b]) {
    handle.addEventListener('input', () => paint(sorted(a.value, b.value)));
    handle.addEventListener('change', () => pick(sorted(a.value, b.value)));
  }
  for (const field of [from, to]) field.addEventListener('change', () => pick(sorted(typed(from, oldest), typed(to, newest))));
  reset.addEventListener('click', () => { pick([oldest, newest]); from.focus({ preventScroll: true }); });
  place([picked.von ?? oldest, picked.bis ?? newest]);
}

/** „von 2015 bis 2020“, „ab 2015“, „bis 2020“ oder „aus 2027“. Leer ohne Filter. */
export function yearsText({ von, bis }) {
  if (von && bis) return von === bis ? `aus ${von}` : `von ${von} bis ${bis}`;
  if (von) return von === new Date().getFullYear() ? `aus ${von}` : `ab ${von}`;
  return bis ? `bis ${bis}` : '';
}
