// „Was schauen wir heute?“: drei Titel von der Watchlist, die zur Zeit und zur Lust passen und gerade bei den eigenen Diensten laufen.
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { filmInfo, filmLink, poster } from './film.js';
import { justWatch, loadShelf } from './streaming.js';

const SHOWN = 3;
/** Minuten, bei Serien je Folge. */
export const TIMES = [['', 'Egal'], ['45', '45 Min.'], ['90', '90 Min.'], ['120', '2 Std.'], ['150', '2,5 Std.']];
/** Worauf man Lust hat und die Genres dazu, wie TMDB sie bei Filmen und Serien nennt. */
const MOODS = {
  lachen: ['Lachen', ['Komödie']],
  spannung: ['Spannung', ['Thriller', 'Krimi', 'Mystery']],
  action: ['Action', ['Action', 'Abenteuer', 'Action & Adventure', 'Western', 'Kriegsfilm', 'War & Politics']],
  gefuehl: ['Gefühl', ['Drama', 'Liebesfilm', 'Soap', 'Musik']],
  welten: ['Andere Welten', ['Science-Fiction', 'Fantasy', 'Sci-Fi & Fantasy']],
  gruseln: ['Gruseln', ['Horror']],
  familie: ['Familie', ['Familie', 'Kids']],
  wissen: ['Wissen', ['Dokumentarfilm', 'Historie']],
};

const keyOf = (film) => `${film.kind}/${film.tmdb_id}`;
const inMood = (film, mood) => !mood || (film.genres ?? '').split(', ').some((g) => MOODS[mood][1].includes(g));
const inTime = (film, time) => !time || (film.runtime > 0 && film.runtime <= Number(time));

// Bleibt beim Zurückgehen stehen, bis die App neu lädt. times zählt, wie oft ein Titel schon vorgeschlagen war.
const kept = { picks: [], times: new Map() };

/** Was schon dasteht und noch passt, bleibt. Den Rest füllt auf, was am seltensten dran war. */
function pick(films) {
  const fitting = new Map(films.map((f) => [keyOf(f), f]));
  const stay = kept.picks.filter((key) => fitting.has(key));
  const times = (key) => kept.times.get(key) ?? 0;
  const fresh = [...fitting.keys()].filter((key) => !stay.includes(key))
    .map((key) => [key, times(key) + Math.random()]).sort((a, b) => a[1] - b[1]).slice(0, SHOWN - stay.length).map(([key]) => key);
  for (const key of fresh) kept.times.set(key, times(key) + 1);
  kept.picks = [...stay, ...fresh];
  return kept.picks.map((key) => fitting.get(key));
}

const suggestion = (film, places) => html`
  <li><a class="tonight-film" href="${filmLink(film)}">${poster(film, 'w342')}<span class="film-main"><strong class="serif-heading">${film.title}</strong>
    <span class="meta-label">${filmInfo(film)}</span>${film.genres ? html`<span class="meta-label">${film.genres}</span>` : ''}
    ${places.length ? html`<span class="body-copy">Läuft bei ${places.map((p) => p.name).join(', ')}</span>` : ''}</span></a></li>`;

export async function tonightView({ root, query, signal }) {
  render(root, html`<div class="page-head"><h1 class="section-title" tabindex="-1">Was schauen wir heute?</h1></div>
    <div class="stack" data-tonight><p class="meta-label" role="status">Ich sehe nach, was wo läuft …</p></div>`);
  const el = $('[data-tonight]', root);
  const { list, films: available, places, chosen, problem } = await loadShelf(signal);
  if (signal.aborted) return;
  const year = new Date().getFullYear();
  // Ohne eigene Dienste zählt die ganze Watchlist, nur nichts, was erst in einem späteren Jahr erscheint.
  const films = chosen ? available : list.filter((f) => !f.started && !(f.year > year));
  const alert = problem ? html`<div class="alert-box" role="alert">${problem}</div>` : '';
  if (!films.length) {
    render(el, html`${alert}${emptyState({
      title: list.length ? 'Gerade läuft nichts davon' : 'Noch nichts vorgemerkt',
      text: list.length ? 'Von deiner Watchlist gibt es zurzeit nichts Neues bei deinen Diensten.' : 'Die Vorschläge kommen von deiner Watchlist. Merke dir dafür erst etwas vor.',
      action: html`<a class="btn" href="${list.length ? '#/settings/dienste' : '#/entdecken'}">${list.length ? 'Meine Dienste' : 'Entdecken'}</a>`,
    })}`);
    return;
  }

  const moods = [['', 'Egal'], ...Object.entries(MOODS).filter(([key]) => films.some((f) => inMood(f, key))).map(([key, [label]]) => [key, label])];
  const valid = (options, value) => (options.some(([key]) => key === value) ? value : '');
  const choice = { zeit: valid(TIMES, query.get('zeit')), lust: valid(moods, query.get('lust')) };
  const buttons = (name, options) => options.map(([key, label]) => html`<button type="button" data-choice="${name}" data-value="${key}">${label}</button>`);
  render(el, html`${alert}
    <div class="stack stack--tight"><h2 class="meta-label" id="tonight-time">Wie viel Zeit habt ihr?</h2><div><div class="seg-group" role="group" aria-labelledby="tonight-time">${buttons('zeit', TIMES)}</div></div></div>
    ${moods.length > 1 ? html`<div class="stack stack--tight"><h2 class="meta-label" id="tonight-mood">Worauf habt ihr Lust?</h2><div><div class="seg-group tonight-moods" role="group" aria-labelledby="tonight-mood">${buttons('lust', moods)}</div></div></div>` : ''}
    <div class="stack" data-picks></div>
    <p class="hint">${chosen ? html`Von deiner Watchlist, was gerade bei deinen Diensten läuft. Angaben von ${justWatch}.`
      : html`Von deiner ganzen Watchlist. <a class="text-link" href="#/settings/dienste">Wähle deine Dienste</a>, dann kommt nur, was dort läuft.`}</p>`);

  const result = $('[data-picks]', el);
  const draw = () => {
    for (const btn of el.querySelectorAll('[data-choice]')) btn.setAttribute('aria-pressed', String(choice[btn.dataset.choice] === btn.dataset.value));
    const inTheMood = films.filter((f) => inMood(f, choice.lust));
    const fitting = inTheMood.filter((f) => inTime(f, choice.zeit));
    const unknown = choice.zeit ? inTheMood.filter((f) => !f.runtime).length : 0;
    const picks = pick(fitting);
    render(result, html`
      <p class="visually-hidden" role="status">${picks.length === 1 ? '1 Vorschlag' : `${picks.length} Vorschläge`}</p>
      ${picks.length ? html`<ul class="tonight">${picks.map((f) => suggestion(f, places(f)))}</ul>`
        : emptyState({ title: 'Dazu passt gerade nichts', action: html`<button type="button" class="btn" data-reset>Auswahl zurücksetzen</button>` })}
      ${unknown ? html`<p class="hint">${unknown === 1 ? 'Ein Titel fehlt' : `${unknown} Titel fehlen`} hier, weil die Laufzeit nicht bekannt ist.</p>` : ''}
      ${fitting.length > picks.length ? html`<div><button type="button" class="btn" data-more>Andere Vorschläge</button></div>` : ''}`);
    $('[data-more]', result)?.addEventListener('click', () => { kept.picks = []; draw(); $('[data-more]', result).focus({ preventScroll: true }); });
    $('[data-reset]', result)?.addEventListener('click', () => { choose({ zeit: '', lust: '' }); $('[data-choice]', el).focus(); });
  };
  const choose = (next) => {
    Object.assign(choice, next);
    // Steht in der Adresse, damit Zurück von einem Titel die Auswahl behält.
    const params = new URLSearchParams(Object.entries(choice).filter(([, v]) => v));
    history.replaceState(null, '', params.size ? `#/heute?${params}` : '#/heute');
    draw();
  };
  for (const btn of el.querySelectorAll('[data-choice]')) btn.addEventListener('click', () => choose({ [btn.dataset.choice]: btn.dataset.value }));
  draw();
}
