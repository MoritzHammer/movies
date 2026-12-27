// Lieblingsfilme und Lieblingsserien als Bild zum Teilen, einzeln oder zusammen.
import { $, html } from '/kit/js/dom.js';
import { openModal } from '/kit/js/ui.js';
import { color, drawPoster, loadImage, readyToShare, wrapText } from './canvas.js';

const [WIDTH, HEIGHT, MARGIN] = [1080, 1920, 80]; // Hochformat wie ein Handy
const INNER = WIDTH - 2 * MARGIN;
const PLACES = 4;
const NAMES = { film: 'Lieblingsfilme', serie: 'Lieblingsserien' };
const CHOICES = [['film', 'Filme'], ['serie', 'Serien'], ['beide', 'Beide']];
// Eine Art allein: vier große Plakate, je zwei nebeneinander, darunter der Titel. Ein einzelnes füllt die ganze Breite.
const GRID = { y: 330, gap: 30, caption: 78 };
// Beide Arten: der erste Platz groß, die anderen klein daneben mit Titel.
const PAIR = { tops: [90, 1010], head: 150, height: 650, gap: 30, small: 26 };

const sans = (size) => `600 ${size}px "Instrument Sans", sans-serif`;
const serif = (size) => `${size}px "Instrument Serif", serif`;

const loadPoster = (film) => film.poster && loadImage(`/api/favorites/${film.kind}/${film.tmdb_id}/poster?${new URLSearchParams({ v: film.poster })}`);

/** Freie Plätze füllt eine Bauhaus-Form, damit auch wenige Titel ein ganzes Bild ergeben. */
function drawShape(ctx, i, { x, y, width, height }) {
  const size = Math.min(width, height);
  const [cx, cy] = [x + width / 2, y + height / 2];
  ctx.fillStyle = color(['--red', '--yellow', '--blue'][i % 3]);
  ctx.beginPath();
  if (i % 3 === 0) ctx.arc(cx, cy, size / 2, 0, 2 * Math.PI);
  else if (i % 3 === 1) ctx.rect(cx - size / 2, cy - size / 2, size, size);
  else { ctx.moveTo(cx - size / 2, cy + size / 2); ctx.arc(cx - size / 2, cy + size / 2, size, -Math.PI / 2, 0); }
  ctx.fill();
}

/** Zwei Titel stehen über Eck, sonst geht es der Reihe nach. */
function order(films) {
  if (films.length === 1) return films;
  return films.length === 2 ? [films[0], null, null, films[1]] : Array.from({ length: PLACES }, (_, i) => films[i] ?? null);
}

function drawGrid(ctx, kind, films, posters) {
  // Bauhaus: Kreis, Viertelkreis und Quadrat oben rechts, wie im Jahresrückblick.
  ctx.fillStyle = color('--red');
  ctx.beginPath(); ctx.arc(WIDTH - 70, 70, 70, 0, 2 * Math.PI); ctx.fill();
  ctx.fillStyle = color('--blue');
  ctx.beginPath(); ctx.moveTo(WIDTH - 140, 0); ctx.arc(WIDTH - 140, 0, 140, Math.PI / 2, Math.PI); ctx.fill();
  ctx.fillStyle = color('--yellow');
  ctx.fillRect(WIDTH - 70, 140, 70, 70);

  ctx.fillStyle = color('--ink');
  ctx.font = sans(44);
  ctx.fillText('Meine', MARGIN, 126);
  ctx.font = serif(156);
  ctx.fillText(NAMES[kind], MARGIN - 6, 264);
  const width = films.length === 1 ? INNER : (INNER - GRID.gap) / 2;
  const height = width * 1.5;
  let shape = 0;
  order(films).forEach((film, i) => {
    const place = { x: MARGIN + (i % 2) * (width + GRID.gap), y: GRID.y + Math.floor(i / 2) * (height + GRID.caption), width, height };
    if (!film) { drawShape(ctx, shape++, place); return; }
    drawPoster(ctx, posters.get(film), film, place);
    ctx.fillStyle = color('--ink');
    ctx.font = sans(32);
    ctx.fillText(wrapText(ctx, film.title, width, 1)[0], place.x, place.y + height + 46);
  });
}

/** Eine Art im gemeinsamen Bild. mirrored stellt den ersten Platz nach rechts. */
function drawSection(ctx, kind, films, posters, top, mirrored) {
  ctx.fillStyle = color('--ink');
  ctx.font = serif(118);
  ctx.fillText(NAMES[kind], MARGIN - 4, top + 96);
  const { height, gap, small } = PAIR;
  const width = height * 2 / 3;
  const y = top + PAIR.head;
  const rowHeight = (height - 2 * small) / 3;
  const rowWidth = rowHeight * 2 / 3;
  const x = mirrored ? WIDTH - MARGIN - width : MARGIN;
  const rowX = mirrored ? MARGIN : MARGIN + width + gap;
  const textWidth = INNER - width - gap - rowWidth - 24;
  drawPoster(ctx, posters.get(films[0]), films[0], { x, y, width, height });
  ctx.fillStyle = color('--ink');
  ctx.font = serif(46);
  ctx.fillText(wrapText(ctx, films[0].title, width, 1)[0], x, y + height + 54);
  for (let i = 0; i < PLACES - 1; i++) {
    const place = { x: rowX, y: y + i * (rowHeight + small), width: rowWidth, height: rowHeight };
    const film = films[i + 1];
    if (!film) { drawShape(ctx, i, { ...place, width: rowHeight }); continue; }
    drawPoster(ctx, posters.get(film), film, place);
    ctx.fillStyle = color('--ink');
    ctx.font = serif(46);
    const lines = wrapText(ctx, film.title, textWidth, 3);
    lines.forEach((line, n) => ctx.fillText(line, rowX + rowWidth + 24, place.y + rowHeight / 2 + 14 + (n - (lines.length - 1) / 2) * 48));
  }
}

async function drawFavorites(choice, chosen) {
  const canvas = Object.assign(document.createElement('canvas'), { width: WIDTH, height: HEIGHT, className: 'share-image' });
  const ctx = canvas.getContext('2d');
  const kinds = choice === 'beide' ? ['film', 'serie'] : [choice];
  const films = kinds.flatMap((kind) => chosen[kind]);
  const [images] = await Promise.all([Promise.all(films.map(loadPoster)), document.fonts.load(serif(156), films.map((f) => f.title).join('')), document.fonts.load(sans(44), films.map((f) => f.title).join(''))]);
  const posters = new Map(films.map((film, i) => [film, images[i]]));
  ctx.fillStyle = color('--paper');
  ctx.fillRect(0, 0, WIDTH, HEIGHT);
  if (kinds.length === 1) drawGrid(ctx, choice, chosen[choice], posters);
  else kinds.forEach((kind, i) => drawSection(ctx, kind, chosen[kind], posters, PAIR.tops[i], i === 1));
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', kinds.map((kind) => `${NAMES[kind]}: ${chosen[kind].map((f) => f.title).join(', ')}.`).join(' '));
  return canvas;
}

/** chosen hält die Reihen beider Arten, start ist die zuerst gezeigte. „Beide“ gibt es nur, wenn keine leer ist. */
export async function shareFavorites(chosen, start) {
  const both = chosen.film.length > 0 && chosen.serie.length > 0;
  const modal = openModal({
    title: 'Teilen', size: 'small',
    body: html`<div class="stack">
      ${both ? html`<div class="seg-group" role="group" aria-label="Was ins Bild kommt">${CHOICES.map(([key, label]) => html`<button type="button" data-choice="${key}">${label}</button>`)}</div>` : ''}
      <div data-image></div>
      <div class="form-actions"><button type="button" class="btn btn--primary" data-share disabled>Teilen</button></div></div>`,
  });
  const button = $('[data-share]', modal.el);
  let last = 0;
  const show = async (choice) => {
    const mine = ++last;
    button.disabled = true;
    for (const btn of modal.el.querySelectorAll('[data-choice]')) btn.setAttribute('aria-pressed', String(btn.dataset.choice === choice));
    const canvas = await drawFavorites(choice, chosen);
    if (mine !== last) return; // Inzwischen ist etwas anderes gewählt.
    $('[data-image]', modal.el).replaceChildren(canvas);
    readyToShare(button, canvas, choice === 'beide' ? 'Lieblingsfilme und Lieblingsserien' : NAMES[choice]);
  };
  for (const btn of modal.el.querySelectorAll('[data-choice]')) btn.addEventListener('click', () => show(btn.dataset.choice));
  await show(start);
}
