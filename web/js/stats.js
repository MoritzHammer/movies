// Statistik aus Tagebuch und Watchlist, im Browser gerechnet. So geht sie auch offline.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { mountFavorites } from './favorites.js';
import { decimal, isDay } from './film.js';
import { bindPeriod, count, inPeriod, periodBar, periodLink, ratedTitles, readPeriod, stars, yearsOf } from './rated.js';
import { barList, mountTaste } from './taste.js';
import { unratedTitles } from './tidy.js';

const CELL = 14;
const STEP = 17;
const TOP = 16; // Platz für die Monatsnamen
const MAX_YEARS = 12;
const MONTHS = ['Jan', 'Feb', 'Mär', 'Apr', 'Mai', 'Jun', 'Jul', 'Aug', 'Sep', 'Okt', 'Nov', 'Dez'];

const iso = (d) => [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
const longDate = (day) => new Date(`${day}T12:00`).toLocaleDateString('de-DE', { dateStyle: 'long' });
const name = (e) => (e.season ? `${e.title}, Staffel ${e.season}` : e.title);

function byDay(entries) {
  const days = new Map();
  for (const e of entries.filter((entry) => isDay(entry.watched_on))) days.set(e.watched_on, [...(days.get(e.watched_on) ?? []), e]);
  return days;
}

/** Ein Quadrat je Tag, eine Spalte je Woche ab Montag. Ohne Jahr die letzten zwölf Monate. */
function calendar(days, year) {
  const last = year ? new Date(year, 11, 31, 12) : new Date();
  const first = year ? new Date(year, 0, 1, 12) : new Date(last.getFullYear(), last.getMonth(), last.getDate() - 364, 12);
  const offset = (first.getDay() + 6) % 7;
  const today = iso(new Date());
  const cells = [];
  const labels = [];
  for (let i = 0; ; i++) {
    const day = new Date(first.getFullYear(), first.getMonth(), first.getDate() + i, 12);
    const key = iso(day);
    if (key > iso(last)) break;
    const x = Math.floor((i + offset) / 7) * STEP;
    // Ein angebrochener Monat am Anfang bekommt nur dann einen Namen, wenn er nicht an den nächsten stößt.
    if (day.getDate() === 1 || (i === 0 && day.getDate() < 15)) labels.push({ x, text: MONTHS[day.getMonth()] });
    const seen = days.get(key) ?? [];
    cells.push({ key, x, y: TOP + ((i + offset) % 7) * STEP, level: Math.min(seen.length, 4), today: key === today, text: `${longDate(key)}: ${seen.length ? seen.map(name).join(', ') : 'nichts eingetragen'}` });
  }
  return { cells, labels, width: cells.at(-1).x + CELL, height: TOP + 6 * STEP + CELL };
}

const calendarSvg = ({ cells, labels, width, height }, label) => html`
  <svg class="heat" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="${label}">
    ${labels.map((l) => html`<text x="${l.x}" y="10">${l.text}</text>`)}
    ${cells.map((c, i) => html`<rect data-cell="${i}" class="heat-${c.level}${c.today ? ' heat-today' : ''}" x="${c.x}" y="${c.y}" width="${CELL}" height="${CELL}" rx="2"><title>${c.text}</title></rect>`)}
  </svg>`;

/** Säulen mit Zahl darüber. */
const columns = (bars) => {
  const max = Math.max(1, ...bars.map((b) => b.n));
  return html`<ul class="columns">${bars.map((b) => html`<li aria-label="${b.long ?? b.label}: ${b.n}" title="${b.long ?? b.label}: ${b.n}">
    <span class="column-value">${b.n || ''}</span><span class="column-bar" data-vars="--value:${(100 * b.n) / max}%"></span><span class="column-label">${b.label}</span></li>`)}</ul>`;
};

const perMonth = (entries) => MONTHS.map((label, i) => ({
  label: label[0], long: new Date(2024, i, 1).toLocaleDateString('de-DE', { month: 'long' }), n: entries.filter((e) => Number(e.watched_on.slice(5, 7)) === i + 1).length,
}));

function perYear(entries) {
  const years = entries.map((e) => Number(e.watched_on.slice(0, 4))).filter((y) => y > 0);
  const last = Math.max(...years);
  const first = Math.max(Math.min(...years), last - MAX_YEARS + 1);
  const bars = Array.from({ length: last - first + 1 }, (_, i) => ({ label: `’${String(first + i).slice(2)}`, long: `${first + i}`, n: years.filter((y) => y === first + i).length }));
  const older = years.filter((y) => y < first).length;
  return older ? [{ label: 'vor', long: `Vor ${first}`, n: older }, ...bars] : bars;
}

const perStar = (rated) => Array.from({ length: 10 }, (_, i) => i + 1).map((r) => ({ label: stars(r), long: `${stars(r)} Sterne`, n: rated.filter((e) => e.rating === r).length }));

/** Bei Gleichstand gewinnt die höhere Zahl. */
const mostGiven = (rated) => perStar(rated).reduce((top, b) => (b.n >= top.n ? b : top)).label;

/** Alles, was früher schon einmal im Tagebuch stand. all ist nach Datum sortiert, neueste zuerst. */
function rewatched(all) {
  const known = new Set();
  return new Set(all.toReversed().filter((e) => {
    const key = [e.kind, e.tmdb_id, e.season].join();
    return known.has(key) || !known.add(key);
  }).map((e) => e.id));
}

export async function statsView({ root, query, signal }) {
  const [all, listed, favorites] = await Promise.all(['/api/diary', '/api/watchlist', '/api/favorites'].map((path) => api.get(path, { signal })));
  render(root, html`<div class="page-head"><h1 class="section-title">Statistik</h1></div>
    <div class="stack stack--loose"><div class="stack" data-numbers hidden></div><div class="favorites-pair" data-favorites-pair></div><div class="stack stack--loose" data-stats></div></div>`);
  mountFavorites($('[data-favorites-pair]', root), { favorites, entries: all });
  const el = $('[data-stats]', root);
  const numbers = $('[data-numbers]', root);
  if (!all.length) {
    render(el, emptyState({ title: 'Noch keine Zahlen', text: 'Sobald etwas im Tagebuch steht, siehst du hier deine Statistik.' }));
    return;
  }
  numbers.hidden = false;
  const years = yearsOf(all);
  const again = rewatched(all);
  const missing = unratedTitles(all).length;
  const period = readPeriod(query, years);

  const draw = () => {
    const { jahr: year, art: kind } = period;
    const ofKind = inPeriod(all, { jahr: '', art: kind });
    const entries = inPeriod(all, period);
    const rated = ratedTitles(entries);
    const days = byDay(ofKind);
    const cal = calendar(days, year && Number(year));
    const active = cal.cells.filter((c) => c.level).length;
    const kpis = [
      ['red', entries.length.toLocaleString('de-DE'), 'Gesehen'],
      ['yellow', rated.length ? decimal(rated.reduce((sum, e) => sum + e.rating, 0) / rated.length / 2) : '0', 'Sterne im Schnitt'],
      ['blue', byDay(entries).size.toLocaleString('de-DE'), 'Tage mit Eintrag'],
      ['green', entries.filter((e) => again.has(e.id)).length.toLocaleString('de-DE'), 'Noch einmal gesehen'],
    ];
    const titles = new Set(ofKind.map((e) => `${e.kind}${e.tmdb_id}`)).size;
    const list = listed.filter((f) => !kind || f.kind === kind);
    const panel = (title, body, sub = '') => html`<section class="panel stack"><div class="stack stack--tight"><h2 class="panel-title">${title}</h2>${sub ? html`<p class="meta-label">${sub}</p>` : ''}</div>${body}</section>`;

    render(numbers, html`${periodBar(period, years)}
      <ul class="kpi-grid">${kpis.map(([color, value, label]) => html`<li class="kpi kpi--${color}"><span class="big-number">${value}</span><span class="meta-label">${label}</span></li>`)}</ul>`);
    render(el, html`
        <div class="row"><a class="btn" href="${periodLink('#/top', { jahr: year, art: kind })}">Top 10 wählen</a><a class="btn" href="${periodLink('#/tierlist', { jahr: year })}">Film-Tierlist</a><a class="btn" href="${periodLink('#/rueckblick', { jahr: year })}">Jahresrückblick zum Teilen</a></div>
        ${panel('Deine Bewertungen', html`${rated.length ? html`<div class="rating-columns" data-rating-columns>${columns(perStar(rated))}</div>
          <div><a class="btn" href="${periodLink('#/bewertungen', period)}">Alle nach Sternen ansehen</a></div>` : html`<p class="body-copy">Noch keine Bewertung.</p>`}
          ${missing ? html`<div><a class="btn" href="#/aufraeumen">${count(missing, 'Titel', 'Titel')} ohne Sterne aufräumen</a></div>` : ''}`,
          rated.length ? `${count(rated.length, 'Titel', 'Titel')} mit Sternen, am häufigsten ${mostGiven(rated)} ★` : '')}
        ${panel(year ? `Kalender ${year}` : 'Letzte 12 Monate', html`
          <div class="heat-scroll" tabindex="0" role="group" aria-label="Kalender, seitlich verschiebbar">${calendarSvg(cal, `${count(active, 'Tag', 'Tage')} mit Eintrag`)}</div>
          <div class="row row--between"><p class="body-copy" role="status" data-day>Tippe auf einen Tag.</p>
            <span class="heat-legend meta-label" aria-hidden="true">Weniger${[0, 1, 2, 3, 4].map((n) => html`<svg class="heat" width="${CELL}" height="${CELL}"><rect class="heat-${n}" width="${CELL}" height="${CELL}" rx="2"/></svg>`)}Mehr</span></div>`)}
        <div class="stats-grid">
          ${year ? panel('Pro Monat', columns(perMonth(entries))) : panel('Pro Jahr', entries.some((e) => /^\d/.test(e.watched_on)) ? columns(perYear(entries)) : html`<p class="body-copy">Noch keine Einträge.</p>`)}
          ${panel('Was du siehst', barList([
            ['film', 'Filme', (e) => e.kind === 'film'],
            ['serie', 'Ganze Serien', (e) => e.kind === 'serie' && !e.season],
            ['serie', 'Einzelne Staffeln', (e) => e.season],
          ].filter(([k]) => !kind || k === kind).map(([, label, test]) => ({ label, n: entries.filter(test).length }))), 'Einträge im Tagebuch')}
          ${panel('Dein Stand', barList([
            { label: 'Gesehen', n: titles },
            { label: 'Schaue ich gerade', n: list.filter((f) => f.started && !f.state).length },
            ...[['pausiert', 'Pausiert'], ['abgebrochen', 'Abgebrochen']].map(([key, label]) => ({ label, n: list.filter((f) => f.state === key).length })).filter((b) => b.n),
            { label: 'Auf der Watchlist', n: list.filter((f) => !f.started).length },
          ]), 'Titel insgesamt, über alle Jahre')}
        </div>
        <div data-taste></div>`);

    mountTaste($('[data-taste]', el), period, signal);
    const scroll = $('.heat-scroll', el);
    // Am Handy passt nicht alles hin: Das Neueste zuerst zeigen.
    if (!year || Number(year) === new Date().getFullYear()) {
      const now = cal.cells.findLast((c) => c.key <= iso(new Date()));
      scroll.scrollLeft = now.x + 2 * STEP - scroll.clientWidth;
    }
    scroll.addEventListener('click', (e) => {
      // Nach Ort statt nach Ziel, damit auch die Lücken zählen.
      const box = $('svg', scroll).getBoundingClientRect();
      const [x, y] = [e.clientX - box.left, e.clientY - box.top];
      const cell = cal.cells.find((c) => x >= c.x - 2 && x < c.x + STEP - 1 && y >= c.y - 2 && y < c.y + STEP - 1);
      if (!cell) return;
      $('.heat-picked', scroll)?.classList.remove('heat-picked');
      $(`[data-cell="${cal.cells.indexOf(cell)}"]`, scroll).classList.add('heat-picked');
      $('[data-day]', el).textContent = cell.text;
    });
    // Abkürzung für Finger und Maus. Mit der Tastatur führt der Knopf darunter zur selben Seite.
    $('[data-rating-columns]', el)?.addEventListener('click', (e) => {
      const bars = [...el.querySelectorAll('[data-rating-columns] li')];
      const rating = bars.indexOf(e.target.closest('li')) + 1;
      if (rated.some((r) => r.rating === rating)) location.hash = periodLink('#/bewertungen', { ...period, sterne: rating });
    });
    bindPeriod(numbers, '#/statistik', period, draw);
  };
  draw();
}
