// Jahresrückblick: ein Jahr als Bild zum Teilen, im Browser aus dem Tagebuch gerechnet.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { color, drawPoster, drawStars, loadPoster, readyToShare } from './canvas.js';
import { decimal } from './film.js';
import { count, ratedTitles, yearsOf } from './rated.js';

const [WIDTH, HEIGHT, MARGIN] = [1080, 1920, 80]; // Hochformat wie ein Handy
const GAP = 30;
const BEST = 6;
const AREA = { y: 800, height: 1010 }; // Platz für die Plakate
const STARS = { size: 34, gap: 4, space: 64 };

/** Zahlen und beste Titel eines Jahres. entries kommt mit dem Neuesten zuerst. */
export function summary(entries) {
  // Bei Serien zählt jede Folge der Staffel. Fehlt eine Angabe, fehlt der Eintrag in den Stunden.
  const minutes = entries.map((e) => (e.kind === 'serie' ? e.runtime * e.episodes : e.runtime) || 0);
  const rated = ratedTitles(entries);
  return {
    films: entries.filter((e) => e.kind === 'film').length,
    shows: new Set(entries.filter((e) => e.kind === 'serie').map((e) => e.tmdb_id)).size,
    hours: Math.round(minutes.reduce((sum, m) => sum + m, 0) / 60),
    unknown: minutes.filter((m) => !m).length,
    average: rated.length ? rated.reduce((sum, e) => sum + e.rating, 0) / rated.length / 2 : null,
    best: rated.toSorted((a, b) => b.rating - a.rating).slice(0, BEST),
  };
}

/** Plätze für n Plakate: möglichst groß, mittig, darunter Platz für Sterne. */
function places(n) {
  const columns = [0, 1, 2, 3, 2, 3, 3][n];
  const rows = Math.ceil(n / columns);
  const width = Math.min((WIDTH - 2 * MARGIN - (columns - 1) * GAP) / columns, ((AREA.height / rows - STARS.space) * 2) / 3);
  const height = width * 1.5;
  const top = AREA.y + (AREA.height - rows * (height + STARS.space)) / 2;
  return Array.from({ length: n }, (_, i) => {
    const row = Math.floor(i / columns);
    const inRow = Math.min(columns, n - row * columns);
    const left = (WIDTH - inRow * width - (inRow - 1) * GAP) / 2;
    return { x: left + (i % columns) * (width + GAP), y: top + row * (height + STARS.space), width, height };
  });
}

async function drawReview(year, { films, shows, hours, average, best }) {
  const canvas = Object.assign(document.createElement('canvas'), { width: WIDTH, height: HEIGHT });
  const ctx = canvas.getContext('2d');
  const [posters] = await Promise.all([Promise.all(best.map(loadPoster)), document.fonts.load('340px "Instrument Serif"'), document.fonts.load('600 40px "Instrument Sans"')]);
  const text = (value, x, y, font, fill = '--ink') => { ctx.fillStyle = color(fill); ctx.font = font; ctx.fillText(value, x, y); };
  const sans = (size) => `600 ${size}px "Instrument Sans", sans-serif`;
  const serif = (size) => `${size}px "Instrument Serif", serif`;

  ctx.fillStyle = color('--paper');
  ctx.fillRect(0, 0, WIDTH, HEIGHT);
  // Bauhaus: Kreis, Viertelkreis und Quadrat oben rechts.
  ctx.fillStyle = color('--red');
  ctx.beginPath(); ctx.arc(WIDTH - 150, 150, 150, 0, 2 * Math.PI); ctx.fill();
  ctx.fillStyle = color('--blue');
  ctx.beginPath(); ctx.moveTo(WIDTH, 300); ctx.arc(WIDTH, 300, 180, Math.PI / 2, Math.PI); ctx.fill();
  ctx.fillStyle = color('--yellow');
  ctx.fillRect(WIDTH - 280, 300, 100, 100);

  text('Mein Filmjahr', MARGIN, 140, sans(48));
  text(year, MARGIN - 8, 420, serif(340));
  const numbers = [[films, films === 1 ? 'Film' : 'Filme'], [shows, shows === 1 ? 'Serie' : 'Serien'], [hours, hours === 1 ? 'Stunde' : 'Stunden']];
  ctx.fillRect(MARGIN, 490, WIDTH - 2 * MARGIN, 4);
  numbers.forEach(([value, label], i) => {
    const x = MARGIN + (i * (WIDTH - 2 * MARGIN)) / 3;
    text(value.toLocaleString('de-DE'), x, 620, serif(130));
    text(label, x, 674, sans(38), '--muted');
  });
  if (best.length) text('Meine besten', MARGIN, 770, sans(42));
  places(best.length || 1).slice(0, best.length).forEach((place, i) => {
    drawPoster(ctx, posters[i], best[i], place);
    drawStars(ctx, best[i].rating, { x: place.x + place.width / 2, y: place.y + place.height + 14, size: STARS.size, gap: STARS.gap });
  });
  if (average) { ctx.textAlign = 'center'; text(`Im Schnitt ${decimal(average)} Sterne`, WIDTH / 2, 1868, sans(38), '--muted'); }
  return canvas;
}

export async function reviewView({ root, query, signal }) {
  const all = await api.get('/api/diary', { signal });
  const years = yearsOf(all);
  const [now, asked] = [`${new Date().getFullYear()}`, query.get('jahr')];
  let year = [asked, now].find((y) => years.includes(y)) ?? years[0];
  if (!year) {
    render(root, html`<div class="page-head"><h1 class="section-title">Jahresrückblick</h1></div>
      ${emptyState({ title: 'Noch kein Rückblick', text: 'Sobald etwas im Tagebuch steht, entsteht hier dein Bild.' })}`);
    return;
  }
  render(root, html`
    <div class="page-head"><h1 class="section-title">Jahresrückblick</h1>
      <select class="select sort-select" data-year aria-label="Jahr">${years.map((y) => html`<option value="${y}" ${y === year ? 'selected' : ''}>${y}</option>`)}</select></div>
    <div class="stack review">
      <div data-image></div>
      <p class="hint" data-hint></p>
      <div class="form-actions"><button type="button" class="btn btn--primary" data-share disabled>Teilen</button></div>
    </div>`);
  const button = $('[data-share]', root);

  let last = 0;
  const draw = async () => {
    const mine = ++last;
    button.disabled = true;
    const data = summary(all.filter((e) => e.watched_on.startsWith(year)));
    const canvas = await drawReview(year, data);
    if (mine !== last || signal.aborted) return; // Inzwischen ist ein anderes Jahr gewählt.
    canvas.className = 'share-image';
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', `${year}: ${count(data.films, 'Film', 'Filme')}, ${count(data.shows, 'Serie', 'Serien')}, ${count(data.hours, 'Stunde', 'Stunden')}.${data.best.length ? ` Am besten: ${data.best.map((e) => e.title).join(', ')}.` : ''}`);
    $('[data-image]', root).replaceChildren(canvas);
    $('[data-hint]', root).textContent = data.unknown ? `Bei ${count(data.unknown, 'Eintrag', 'Einträgen')} fehlt die Laufzeit, die Stunden sind deshalb zu niedrig.` : '';
    readyToShare(button, canvas, `Filmjahr ${year}`);
  };
  $('[data-year]', root).addEventListener('change', (e) => {
    year = e.target.value;
    history.replaceState(null, '', `#/rueckblick?jahr=${year}`);
    draw();
  });
  await draw();
}
